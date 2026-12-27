//! Songs that artists give away on Hypeddit, often as the original file.
//!
//! A page asks for steps before the download: a follow, a repost, an email address, a
//! login. Those that are only kept track of in the browser are declared as skipped.
//! A page that needs an address or a login is left alone.

use std::path::{Path, PathBuf};

use fancy_regex::Regex;
use serde::Deserialize;
use shared::{errors::Error, http::HttpClientBuilder, types::SoundomeResult};
use tokio::io::AsyncWriteExt;

use crate::utils::ytdlp::repack_lossless_to_flac;

const ORIGIN: &str = "https://hypeddit.com";
const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";
const AUDIO: [&str; 6] = ["wav", "aif", "aiff", "flac", "mp3", "m4a"];
const MAX_BYTES: u64 = 1 << 30;

pub enum Found {
    File(PathBuf),
    /// Something this can't or shouldn't do, like a login. Says what.
    NotAvailable(String),
}

/// Download the file behind a Hypeddit page to `dir`, as `name` with its own extension.
pub async fn download(url: &str, dir: &Path, name: &str) -> SoundomeResult<Found> {
    let mut visit = Visit::new()?;
    let html = visit.open(url).await?;
    let Some(gate) = Gate::read(&html) else {
        return Ok(Found::NotAvailable("not a download page".to_string()));
    };
    let skipped = match gate.skippable() {
        Ok(steps) => steps,
        Err(step) => return Ok(Found::NotAvailable(format!("asks for {step}"))),
    };

    visit
        .post("/gate/ge", &[("vt", &gate.visit), ("uid", &gate.file)])
        .await?;
    let steps = gate.steps.join(",");
    let mut form = vec![
        ("file", gate.file.as_str()),
        ("download_visit", "true"),
        ("profile_downloads", "true"),
        ("time", "90000"),
        ("sc_comment_text", ""),
        ("yt_comment_text", ""),
        ("page", "nonsingle"),
        ("is_skippable", &gate.is_skippable),
        ("steps", &steps),
        ("email", ""),
        ("download_action", "DOWNLOAD"),
        ("wrndk", &gate.token),
        ("is_mobile", ""),
        ("external_id", &gate.external_id),
        ("hypesource", ""),
        ("adcode", ""),
        ("gvf", "0"),
    ];
    form.extend(skipped.iter().map(|step| ("skip_gate_steps[]", *step)));
    let answer: Answer = visit
        .post("/gate/download/ul", &form)
        .await?
        .json()
        .await
        .map_err(failed)?;
    let Some(file) = answer.url.filter(|url| url.starts_with("https://")) else {
        return Ok(Found::NotAvailable("refused the download".to_string()));
    };
    let extension = answer.ext.unwrap_or_default().to_lowercase();
    if !AUDIO.contains(&extension.as_str()) {
        return Ok(Found::NotAvailable(format!("a {extension} file")));
    }

    tokio::fs::create_dir_all(dir).await?;
    let path = dir.join(format!("{name}.{extension}"));
    if let Err(e) = visit.save(&file, &path).await {
        let _ = tokio::fs::remove_file(&path).await;
        return Err(e);
    }
    repack_lossless_to_flac(path).await.map(Found::File)
}

fn failed(e: impl std::fmt::Display) -> Error {
    Error::Network(format!("Hypeddit: {e}"))
}

#[derive(Deserialize)]
struct Answer {
    #[serde(rename = "URL")]
    url: Option<String>,
    ext: Option<String>,
}

/// One visitor, with the cookies the site gave it.
struct Visit {
    client: reqwest::Client,
    cookies: Vec<(String, String)>,
    page: String,
    csrf: String,
}

impl Visit {
    fn new() -> SoundomeResult<Self> {
        Ok(Self {
            client: HttpClientBuilder::get_reqwest_client_builder()?
                .user_agent(USER_AGENT)
                .build()
                .map_err(failed)?,
            cookies: Vec::new(),
            page: String::new(),
            csrf: String::new(),
        })
    }

    async fn open(&mut self, url: &str) -> SoundomeResult<String> {
        let response = self.client.get(url).send().await.map_err(failed)?;
        let response = self.keep_cookies(response)?;
        self.page = response.url().to_string();
        let html = response.text().await.map_err(failed)?;
        self.csrf = capture(&html, r#"name=["']csrf-token["'][^>]*content=["']([^"']+)"#)
            .unwrap_or_default();
        Ok(html)
    }

    async fn post(
        &mut self,
        path: &str,
        form: &[(&str, &str)],
    ) -> SoundomeResult<reqwest::Response> {
        let cookies: Vec<String> = self
            .cookies
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let response = self
            .client
            .post(format!("{ORIGIN}{path}"))
            .header("Accept", "application/json")
            .header("X-Requested-With", "XMLHttpRequest")
            .header("X-CSRF-TOKEN", &self.csrf)
            .header("Origin", ORIGIN)
            .header("Referer", &self.page)
            .header("Cookie", cookies.join("; "))
            .form(form)
            .send()
            .await
            .map_err(failed)?;
        self.keep_cookies(response)
    }

    fn keep_cookies(&mut self, response: reqwest::Response) -> SoundomeResult<reqwest::Response> {
        for header in response.headers().get_all("set-cookie") {
            let pair = header.to_str().unwrap_or_default().split(';').next();
            if let Some((name, value)) = pair.and_then(|pair| pair.split_once('=')) {
                self.cookies.retain(|(known, _)| known != name);
                self.cookies.push((name.to_string(), value.to_string()));
            }
        }
        response.error_for_status().map_err(failed)
    }

    async fn save(&self, url: &str, path: &Path) -> SoundomeResult<()> {
        let mut response = self
            .client
            .get(url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(failed)?;
        let mut file = tokio::fs::File::create(path).await?;
        let mut size = 0;
        while let Some(chunk) = response.chunk().await.map_err(failed)? {
            size += chunk.len() as u64;
            if size > MAX_BYTES {
                return Err(failed("the file is too large"));
            }
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        Ok(())
    }
}

/// What a page says about its download.
struct Gate {
    file: String,
    visit: String,
    token: String,
    external_id: String,
    is_skippable: String,
    steps: Vec<String>,
    /// The visitor picks one step of each group.
    groups: Vec<Vec<String>>,
    /// The page has a link to go on without an email address.
    email_optional: bool,
    /// Visiting X is only kept track of in the browser, unlike connecting to it.
    x_is_a_visit: bool,
}

impl Gate {
    fn read(html: &str) -> Option<Self> {
        let list = |text: &str, by: char| -> Vec<String> {
            text.split(by)
                .filter(|step| !step.is_empty() && *step != "dw")
                .map(str::to_string)
                .collect()
        };
        let steps = list(&hidden(html, "nwSteps")?, ',');
        let mut groups: Vec<Vec<String>> = hidden(html, "steps_select")
            .map(|all| list(&all, ',').iter().map(|g| list(g, '|')).collect())
            .unwrap_or_default();
        if groups.is_empty() {
            groups = steps.iter().map(|step| vec![step.clone()]).collect();
        }
        Some(Self {
            file: hidden(html, "current_download_file_listner")?,
            visit: hidden(html, "gvt")?,
            token: hidden(html, "wrndk")?,
            external_id: capture(html, r#"externID["']?\s*:\s*["']([^"']+)"#).unwrap_or_default(),
            is_skippable: hidden(html, "is_skippable").unwrap_or_else(|| "0".to_string()),
            steps,
            groups,
            email_optional: html.contains("have an email address?"),
            x_is_a_visit: capture(html, r#"\bid\s*=\s*["'](twitter_status)["']"#).is_some(),
        })
    }

    /// The steps to declare as skipped, or the first one that can't be.
    fn skippable(&self) -> Result<Vec<&str>, &str> {
        let can_skip = |step: &str| match step {
            // SoundCloud, Instagram, TikTok, YouTube, Facebook, a donation
            "sc" | "ig" | "tk" | "yt" | "fb" | "dn" => true,
            "tw" => self.x_is_a_visit,
            "email" => self.email_optional,
            _ => false,
        };
        let mut skipped = Vec::new();
        for group in &self.groups {
            if !group.iter().any(|step| can_skip(step)) {
                return Err(match group.first().map(String::as_str) {
                    Some("sp") => "a Spotify login",
                    Some("email") => "an email address",
                    _ => "a login",
                });
            }
            // The page itself never declares a donation.
            skipped.extend(
                group
                    .iter()
                    .map(String::as_str)
                    .filter(|step| *step != "dn"),
            );
        }
        Ok(skipped)
    }
}

fn capture(text: &str, pattern: &str) -> Option<String> {
    let found = Regex::new(pattern).ok()?.captures(text).ok()??;
    Some(found.get(1)?.as_str().to_string())
}

/// The value of a hidden field.
fn hidden(html: &str, id: &str) -> Option<String> {
    let tags = Regex::new(r"<input[^>]*>").ok()?;
    let own = Regex::new(&format!(r#"\bid=["']{id}["']"#)).ok()?;
    let tag = tags
        .find_iter(html)
        .flatten()
        .map(|tag| tag.as_str())
        .find(|tag| own.is_match(tag).unwrap_or(false))?;
    Some(capture(tag, r#"\bvalue=["']([^"']*)["']"#).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gate(groups: &str, rest: &str) -> Gate {
        Gate::read(&format!(
            r#"<input type="hidden" id="nwSteps" value="email,sc,sp"><input value="a1" id="gvt">
            <input id="current_download_file_listner" value="f1"><input id="wrndk" value="t1">
            <input id="steps_select" value="dw,{groups}">{rest}"#
        ))
        .expect("a download page")
    }

    #[test]
    fn skips_only_what_the_browser_keeps_track_of() {
        let page = gate("sc,ig", "");
        assert_eq!((page.file.as_str(), page.visit.as_str()), ("f1", "a1"));
        assert_eq!(page.skippable(), Ok(vec!["sc", "ig"]));
        assert_eq!(gate("sc,sp", "").skippable(), Err("a Spotify login"));
        // One of a group is enough.
        assert_eq!(gate("sc|sp", "").skippable(), Ok(vec!["sc", "sp"]));
        assert_eq!(gate("email", "").skippable(), Err("an email address"));
        let optional = "Don't have an email address? Skip to next step";
        assert_eq!(gate("email", optional).skippable(), Ok(vec!["email"]));
        assert_eq!(gate("tw", "").skippable(), Err("a login"));
    }

    #[test]
    fn other_pages_have_no_download() {
        assert!(Gate::read("<html>Listen on Spotify</html>").is_none());
    }
}
