//! Audio to listen to before anything is downloaded for real: another version of a
//! track, and a clip of the original when its own site doesn't let it be played.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
    time::Duration,
};

use config::Config;
use fancy_regex::Regex;
use fetcher::soundcloud::Soundcloud;
use shared::{errors::Error, http::HttpClientBuilder, models::Track, types::SoundomeResult};

use crate::utils::ytdlp::fetch_sample;

const KEPT: Duration = Duration::from_secs(24 * 60 * 60);
/// How far the length of the same recording can differ between two shops.
const SAME_LENGTH_SECS: i32 = 5;

/// The audio behind a version on YouTube, in full, or the clip Spotify has of it.
pub async fn version(url: &str) -> SoundomeResult<PathBuf> {
    let page = reqwest::Url::parse(url).map_err(|e| Error::Custom(e.to_string()))?;
    match (page.scheme(), page.host_str().unwrap_or_default()) {
        ("https", "www.youtube.com" | "music.youtube.com" | "youtu.be") => {
            kept(url, |stem| async move { fetch_sample(url, &stem).await }).await
        }
        ("https", "open.spotify.com") => {
            kept(url, |stem| async move {
                let html = get(&url.replace("/track/", "/embed/track/")).await?;
                let clip = Regex::new(r#""audioPreview":\{"url":"(https://[^"]+)""#)
                    .ok()
                    .and_then(|re| Some(re.captures(&html).ok()??.get(1)?.as_str().to_string()))
                    .ok_or_else(|| Error::NotFound(format!("clip for {url}")))?;
                save(&clip, &stem).await
            })
            .await
        }
        _ => Err(Error::Custom(format!("cannot play {url}"))),
    }
}

/// A clip of the very recording that is on SoundCloud, found by its ISRC on Deezer.
pub async fn original(track: &Track) -> SoundomeResult<PathBuf> {
    let missing = || Error::NotFound(format!("clip of {}", track.display()));
    let page = track.get_source().and_then(|s| s.external_url);
    let page = &page.ok_or_else(missing)?;
    kept(page, |stem| async move {
        // SoundCloud knows it from the label; ours can come from a match.
        let official = Soundcloud::new().await?.isrc(page).await?;
        let isrc = official.or_else(|| track.get_isrc()).ok_or_else(missing)?;
        let answer = get(&format!("https://api.deezer.com/track/isrc:{isrc}")).await?;
        let found: serde_json::Value =
            serde_json::from_str(&answer).map_err(|e| Error::Internal(e.to_string()))?;
        let same_length = match (track.duration, found["duration"].as_i64()) {
            (Some(ours), Some(theirs)) => (ours - theirs as i32).abs() <= SAME_LENGTH_SECS,
            _ => true,
        };
        let clip = found["preview"].as_str().filter(|url| !url.is_empty());
        save(clip.filter(|_| same_length).ok_or_else(missing)?, &stem).await
    })
    .await
}

/// The file for `url`, fetched only if it isn't there yet. `fetch` gets its path without
/// an extension.
async fn kept<F, Fut>(url: &str, fetch: F) -> SoundomeResult<PathBuf>
where
    F: FnOnce(PathBuf) -> Fut,
    Fut: std::future::Future<Output = SoundomeResult<PathBuf>>,
{
    static FETCHING: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
        LazyLock::new(Default::default);

    let name: String = url.chars().filter(char::is_ascii_alphanumeric).collect();
    let dir = Path::new(&Config::get().general.temp_download_dir).join("samples");
    // The card asks for it ahead, and the play button again while that still runs.
    let turn = {
        let mut fetching = FETCHING.lock().unwrap_or_else(|e| e.into_inner());
        Arc::clone(fetching.entry(name.clone()).or_default())
    };
    let _turn = turn.lock().await;

    std::fs::create_dir_all(&dir)?;
    let mut ready = None;
    for entry in std::fs::read_dir(&dir)?.flatten() {
        let path = entry.path();
        let age = entry.metadata().and_then(|m| m.modified()).ok();
        if age
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|a| a > KEPT)
        {
            let _ = std::fs::remove_file(&path);
        } else if path.file_stem().is_some_and(|stem| stem == name.as_str())
            && path.extension().is_some_and(|ext| ext != "part")
        {
            ready = Some(path);
        }
    }
    match ready {
        Some(path) => Ok(path),
        None => fetch(dir.join(name)).await,
    }
}

async fn get(url: &str) -> SoundomeResult<String> {
    let answer = HttpClientBuilder::get_reqwest_client()?.get(url).send();
    let answer = answer.await.and_then(|r| r.error_for_status());
    let text = answer.map_err(|e| Error::Network(e.to_string()))?.text();
    text.await.map_err(|e| Error::Network(e.to_string()))
}

async fn save(url: &str, stem: &Path) -> SoundomeResult<PathBuf> {
    let answer = HttpClientBuilder::get_reqwest_client()?.get(url).send();
    let answer = answer.await.and_then(|r| r.error_for_status());
    let bytes = answer.map_err(|e| Error::Network(e.to_string()))?.bytes();
    let bytes = bytes.await.map_err(|e| Error::Network(e.to_string()))?;
    let path = stem.with_extension("mp3");
    std::fs::write(&path, &bytes)?;
    Ok(path)
}
