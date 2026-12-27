//! The connected YouTube Music account.
//!
//! Connected like a TV: the user types a short code at google.com/device. Google
//! only accepts that login from YouTube's TV app, so the account's playlists are
//! read the way a TV shows them. It covers YouTube alone and renews itself.

use std::{
    path::PathBuf,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use config::Config;
use rustypipe::{
    cache::FileStorage,
    client::{ClientType, RustyPipe},
    error::{AuthError, Error as YtError},
};
use serde_json::{json, Value};
use shared::{errors::Error, http::HttpClientBuilder, types::SoundomeResult};

/// A code waiting to be approved.
#[derive(Debug, Clone)]
pub struct Code {
    pub code: String,
    pub url: String,
}

#[derive(Default)]
struct Account {
    /// Kept, because it caches the login and what else it needs.
    client: Option<RustyPipe>,
    login: Option<(Code, tokio::task::AbortHandle)>,
}

static ACCOUNT: LazyLock<Mutex<Account>> = LazyLock::new(Mutex::default);

fn account() -> MutexGuard<'static, Account> {
    ACCOUNT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn path() -> PathBuf {
    Config::get().youtube_music_session_path()
}

/// The storage file is only readable by the user running the server.
fn build() -> SoundomeResult<RustyPipe> {
    RustyPipe::builder()
        .no_reporter()
        .storage(Box::new(FileStorage::new(path())))
        .build_with_client(HttpClientBuilder::get_reqwest_client_builder()?)
        .map_err(|e| Error::Internal(format!("YouTube Music client: {e}")))
}

fn client() -> Option<RustyPipe> {
    let mut account = account();
    if account.client.is_none() && path().is_file() {
        account.client = build()
            .inspect_err(|e| tracing::warn!("Cannot use the YouTube Music account: {e}"))
            .ok();
    }
    account
        .client
        .clone()
        .filter(|c| c.query().auth_enabled(ClientType::Tv))
}

pub fn is_connected() -> bool {
    client().is_some()
}

/// The code still waiting to be approved, if any.
pub fn pending() -> Option<Code> {
    account().login.as_ref().map(|(code, _)| code.clone())
}

/// Get a code for the user to approve, and wait for that in the background.
pub async fn begin_login() -> SoundomeResult<Code> {
    let client = build()?;
    let device = client
        .user_auth_get_code()
        .await
        .map_err(|e| Error::Network(format!("YouTube sign-in: {e}")))?;
    let code = Code {
        code: device.user_code.clone(),
        url: device.verification_url.clone(),
    };

    let waiting = tokio::spawn(async move {
        let expires = Instant::now() + Duration::from_secs(device.expires_in.into());
        let mut interval = Duration::from_secs(device.interval.max(1).into());
        let connected = loop {
            tokio::time::sleep(interval).await;
            if Instant::now() >= expires {
                break false;
            }
            match client.user_auth_login(&device).await {
                Ok(true) => break true,
                Ok(false) => {}
                Err(YtError::Auth(AuthError::Other(e))) if e.starts_with("slow_down") => {
                    interval += Duration::from_secs(5);
                }
                Err(YtError::Auth(e)) => {
                    tracing::info!("YouTube sign-in ended: {e}");
                    break false;
                }
                // The connection, which may be back at the next try.
                Err(e) => tracing::warn!("YouTube sign-in: {e}"),
            }
        };
        let mut account = account();
        account.login = None;
        if connected {
            account.client = Some(client);
        }
    });
    let replaced = account()
        .login
        .replace((code.clone(), waiting.abort_handle()));
    if let Some((_, waiting)) = replaced {
        waiting.abort();
    }
    Ok(code)
}

/// Stop waiting for a code to be approved.
pub fn cancel_login() {
    if let Some((_, waiting)) = account().login.take() {
        waiting.abort();
    }
}

/// Forget the login, and tell Google it is no longer used.
pub async fn disconnect() -> SoundomeResult<()> {
    cancel_login();
    let client = client();
    account().client = None;
    if let Some(client) = client {
        if let Err(e) = client.user_auth_logout().await {
            tracing::warn!("Could not revoke the YouTube login: {e}");
        }
    }
    match std::fs::remove_file(path()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::Custom(format!(
            "Cannot remove the YouTube Music login: {e}"
        ))),
        _ => Ok(()),
    }
}

/// Ask for a page as the connected account.
async fn browse(body: Value) -> SoundomeResult<Value> {
    let client =
        client().ok_or_else(|| Error::Custom("YouTube Music is not connected".to_string()))?;
    let raw = client
        .query()
        .authenticated()
        .raw(ClientType::Tv, "browse", &body)
        .await
        .map_err(|e| Error::Network(format!("YouTube Music account: {e}")))?;
    Ok(serde_json::from_str(&raw)?)
}

/// All tiles of a page: playlists in the library, tracks in a playlist.
/// The second value tells whether that is all of them.
pub(super) async fn tiles(browse_id: &str) -> SoundomeResult<(Vec<Value>, bool)> {
    /// A page holds about 15.
    const MAX_PAGES: usize = 700;
    let mut page = browse(json!({ "browseId": browse_id })).await?;
    let mut tiles = Vec::new();
    for _ in 0..MAX_PAGES {
        let Some(list) = tile_list(&mut page) else {
            if tiles.is_empty() {
                return Err(Error::NotFound(format!("YouTube Music page {browse_id}")));
            }
            return Ok((tiles, false));
        };
        let next = list
            .pointer("/continuations/0/nextContinuationData/continuation")
            .and_then(Value::as_str)
            .map(str::to_string);
        for key in ["items", "contents"] {
            if let Some(items) = list.get_mut(key).and_then(Value::as_array_mut) {
                tiles.extend(
                    items
                        .iter_mut()
                        .filter_map(|item| item.get_mut("tileRenderer").map(Value::take)),
                );
            }
        }
        let Some(next) = next else {
            return Ok((tiles, true));
        };
        page = browse(json!({ "continuation": next })).await?;
    }
    Ok((tiles, false))
}

/// The part of a page that holds its tiles.
fn tile_list(page: &mut Value) -> Option<&mut Value> {
    const LISTS: [&str; 4] = [
        "gridRenderer",
        "playlistVideoListRenderer",
        "gridContinuation",
        "playlistVideoListContinuation",
    ];
    match page {
        Value::Object(fields) => {
            if let Some(key) = LISTS.iter().find(|key| fields.contains_key(**key)) {
                return fields.get_mut(*key);
            }
            fields.values_mut().find_map(tile_list)
        }
        Value::Array(items) => items.iter_mut().find_map(tile_list),
        _ => None,
    }
}

/// The text of a tile's title or line, which comes in three shapes.
pub(super) fn text(node: &Value) -> Option<String> {
    let plain = node
        .get("simpleText")
        .or_else(|| node.get("content"))
        .and_then(Value::as_str);
    let text = match plain {
        Some(text) => text.to_string(),
        None => node
            .get("runs")?
            .as_array()?
            .iter()
            .filter_map(|run| run["text"].as_str())
            .collect(),
    };
    (!text.is_empty()).then_some(text)
}

/// The title of a tile and the lines below it.
pub(super) fn title_and_lines(tile: &Value) -> Option<(String, Vec<String>)> {
    let details = tile.pointer("/metadata/tileMetadataRenderer")?;
    let lines = details["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|line| {
            line["lineRenderer"]["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|item| text(&item["lineItemRenderer"]["text"]))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    Some((text(&details["title"])?, lines))
}
