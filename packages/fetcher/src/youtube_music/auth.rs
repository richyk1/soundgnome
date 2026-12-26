//! The connected YouTube Music account.
//!
//! Google refuses its device-code logins for YouTube Music, so the account is
//! connected with the cookies of a signed-in browser session. They open the whole
//! Google account, so they stay in their own private file, apart from the cache
//! the anonymous client writes, and are only sent to read playlists.

use std::{
    path::PathBuf,
    sync::{LazyLock, Mutex, PoisonError},
};

use config::Config;
use rustypipe::{
    cache::FileStorage,
    client::{RustyPipe, RustyPipeQuery},
    error::{AuthError, Error as YtError},
};
use shared::{errors::Error, http::HttpClientBuilder, types::SoundomeResult};

/// Reading the file and starting a client for every request would be wasteful.
static CLIENT: LazyLock<Mutex<Option<RustyPipe>>> = LazyLock::new(|| Mutex::new(None));

fn path() -> PathBuf {
    Config::get().youtube_music_session_path()
}

fn build(keep: bool) -> SoundomeResult<RustyPipe> {
    let builder = RustyPipe::builder().no_reporter();
    let builder = if keep {
        builder.storage(Box::new(FileStorage::new(path())))
    } else {
        builder.no_storage()
    };
    let http = HttpClientBuilder::get_reqwest_client_builder()?;
    builder
        .build_with_client(http)
        .map_err(|e| Error::Internal(format!("YouTube Music client: {e}")))
}

pub fn is_connected() -> bool {
    path().is_file()
}

/// Queries as the connected account. `None` when there is none.
pub(super) fn query() -> Option<RustyPipeQuery> {
    if !is_connected() {
        return None;
    }
    let mut client = CLIENT.lock().unwrap_or_else(PoisonError::into_inner);
    if client.is_none() {
        *client = build(true)
            .inspect_err(|e| tracing::warn!("Cannot use the YouTube Music account: {e}"))
            .ok();
    }
    client.as_ref().map(|c| c.query().authenticated())
}

/// Connect with what was copied from the browser. `Ok(false)` when it holds no
/// YouTube login, or YouTube no longer accepts it; a previous one is then kept.
pub async fn connect(copied: &str) -> SoundomeResult<bool> {
    let Some(cookie) = cookie_header(copied) else {
        return Ok(false);
    };
    match build(false)?.user_auth_set_cookie(cookie.as_str()).await {
        Ok(()) => {}
        Err(YtError::Auth(AuthError::NoLogin)) => return Ok(false),
        Err(e) => return Err(Error::Network(format!("YouTube: {e}"))),
    }
    disconnect()?;
    let client = build(true)?;
    client
        .user_auth_set_cookie(cookie)
        .await
        .map_err(|e| Error::Network(format!("YouTube: {e}")))?;
    *CLIENT.lock().unwrap_or_else(PoisonError::into_inner) = Some(client);
    Ok(true)
}

pub fn disconnect() -> SoundomeResult<()> {
    *CLIENT.lock().unwrap_or_else(PoisonError::into_inner) = None;
    match std::fs::remove_file(path()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::Custom(format!(
            "Cannot remove the YouTube Music login: {e}"
        ))),
        _ => Ok(()),
    }
}

/// The cookies in a cookies.txt file, a request copied as cURL, or a copied
/// `Cookie` header. `None` without the cookie requests are signed with.
fn cookie_header(copied: &str) -> Option<String> {
    let header = if copied.lines().any(|l| l.split('\t').count() >= 7) {
        from_cookies_txt(copied)
    } else {
        from_request(copied).trim().to_string()
    };
    let signed_in = header
        .split(';')
        .any(|c| c.trim().starts_with("SAPISID=") && c.trim().len() > "SAPISID=".len());
    (signed_in && !header.contains(char::is_control)).then_some(header)
}

fn from_cookies_txt(text: &str) -> String {
    text.lines()
        .map(|line| line.trim().trim_start_matches("#HttpOnly_"))
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.as_slice() {
                [domain, _, _, _, _, name, value, ..] => domain
                    .trim_start_matches('.')
                    .eq("youtube.com")
                    .then(|| format!("{name}={value}")),
                _ => None,
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn from_request(text: &str) -> String {
    // Windows copies cURL commands with carets as escapes.
    let text = text.replace('^', "");
    let lower = text.to_ascii_lowercase();
    let start = ["cookie:", "-b '", "-b \"", "--cookie '", "--cookie \""]
        .iter()
        .filter_map(|marker| lower.find(marker).map(|at| at + marker.len()))
        .min()
        .unwrap_or(0);
    text[start..]
        .trim_start()
        .split(['\'', '"', '\n', '\r'])
        .next()
        .unwrap_or_default()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::cookie_header;

    #[test]
    fn finds_the_cookies_however_they_were_copied() {
        let wanted = Some("SID=a; SAPISID=b/c".to_string());
        for copied in [
            "SID=a; SAPISID=b/c",
            "  Cookie: SID=a; SAPISID=b/c\n",
            "curl 'https://music.youtube.com/' \\\n  -H 'accept: */*' \\\n  -b 'SID=a; SAPISID=b/c' \\\n  -H 'x: y'",
            "curl ^\"https://music.youtube.com/^\" ^\n  -H ^\"cookie: SID=a; SAPISID=b/c^\" ^\n",
            "# Netscape HTTP Cookie File\n#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t1\tSID\ta\n.google.com\tTRUE\t/\tTRUE\t1\tSID\tno\n.youtube.com\tTRUE\t/\tTRUE\t1\tSAPISID\tb/c\n",
        ] {
            assert_eq!(cookie_header(copied), wanted, "{copied}");
        }
    }

    #[test]
    fn signed_out_cookies_are_refused() {
        for copied in ["", "PREF=x; VISITOR=y", "__Secure-3PAPISID=b", "SAPISID="] {
            assert_eq!(cookie_header(copied), None, "{copied}");
        }
    }
}
