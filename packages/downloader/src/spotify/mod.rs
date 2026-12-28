//! Spotify audio download provider, backed by SpotiRip Lossless.
//!
//! Metadata, Liked Songs, and catalogue reads stay on the librespot Rust stack
//! (see [`auth`] and [`metadata`]); the audio itself is downloaded by shelling
//! out to the SpotiRip Lossless CLI with the same stored Premium session. It
//! prefers FLAC lossless when offered and falls back to the best OGG/AAC.
//! Audio only: no Widevine `.wvd` is required.

pub mod auth;
mod metadata;
mod spotirip;

use std::path::PathBuf;

use async_trait::async_trait;
use librespot_core::{SpotifyId, SpotifyUri};
use librespot_metadata::{Metadata, Track as SpotifyTrack};
use shared::{
    errors::Error,
    models::{Platform, Reference, ReferenceType, Track},
    types::SoundomeResult,
};

use crate::Provider;

pub struct Spotify;

/// Extract the base62 track id from a source/provider value, accepting an
/// `open.spotify.com/track/<id>` URL, a `spotify:track:<id>` URI, or a bare id.
fn extract_track_id(value: &str) -> SoundomeResult<String> {
    if let Some(rest) = value.strip_prefix("spotify:track:") {
        return Ok(rest.to_string());
    }
    if let Some(idx) = value.find("/track/") {
        let id = value[idx + "/track/".len()..]
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("");
        if !id.is_empty() {
            return Ok(id.to_string());
        }
    }
    if !value.is_empty() && value.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Ok(value.to_string());
    }
    Err(Error::Custom(format!(
        "cannot extract a Spotify track id from '{value}'"
    )))
}

/// List ALL of the user's Liked Songs via the librespot session's native
/// collection endpoint (`spclient` + login5 auth), avoiding the throttled
/// `/me/tracks` Web API. The first page comes back as a protobuf `Context`;
/// subsequent pages are JSON fetched via `next_page_url`. Resolves per-track
/// metadata (skipping any that fail).
pub async fn liked_tracks() -> SoundomeResult<fetcher::spotify::session::SavedTracks> {
    let session = auth::session().await?;
    let user = session.username();
    let spclient = session.spclient();

    let ctx = spclient
        .get_context(&format!("spotify:user:{user}:collection"))
        .await
        .map_err(|e| Error::Custom(format!("Spotify collection request failed: {e}")))?;

    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut uris: Vec<String> = Vec::new();
    for page in &ctx.pages {
        for t in &page.tracks {
            let u = t.uri();
            if u.starts_with("spotify:track:") && seen.insert(u.to_string()) {
                uris.push(u.to_string());
            }
        }
    }
    let mut next: Option<String> = ctx.pages.iter().rev().find_map(|p| {
        let n = p.next_page_url();
        (!n.is_empty()).then(|| n.to_string())
    });

    // Follow next_page_url until exhausted. A visited set guards against loops.
    let mut visited: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut complete = true;
    while let Some(url) = next.take() {
        if !visited.insert(url.clone()) {
            break;
        }
        let bytes = match spclient.get_next_page(&url).await {
            Ok(b) => b,
            Err(e) => {
                tracing::warn!("Spotify collection next page failed: {e}");
                complete = false;
                break;
            }
        };
        let json: serde_json::Value = match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("Spotify collection page parse failed: {e}");
                complete = false;
                break;
            }
        };
        collect_track_uris(&json, &mut seen, &mut uris);
        next = find_next_page_url(&json);
    }

    tracing::info!(
        "Spotify collection: {} liked track uris across all pages",
        uris.len()
    );

    let total = uris.len();
    let mut out = Vec::new();
    let mut unread = Vec::new();
    for (i, uri) in uris.iter().enumerate() {
        let id = uri.rsplit(':').next().unwrap_or("").to_string();
        let Ok(sid) = SpotifyId::from_base62(&id) else {
            continue;
        };
        let track = match SpotifyTrack::get(&session, &SpotifyUri::Track { id: sid }).await {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!("Spotify metadata for {} failed: {}", uri, e);
                unread.push(format!("https://open.spotify.com/track/{id}"));
                continue;
            }
        };
        out.push(fetcher::spotify::session::SavedTrack {
            id: id.clone(),
            title: track.name.clone(),
            artist: track
                .artists
                .first()
                .map(|a| a.name.clone())
                .unwrap_or_default(),
            album: Some(track.album.name.clone()),
            duration_secs: Some(track.duration / 1000),
            artwork_url: None,
            spotify_url: format!("https://open.spotify.com/track/{id}"),
        });
        if (i + 1) % 50 == 0 {
            tracing::info!("Spotify collection: resolved metadata {}/{}", i + 1, total);
        }
    }

    if out.is_empty() {
        return Err(Error::Custom(
            "Spotify collection returned no resolvable liked tracks".to_string(),
        ));
    }
    tracing::info!(
        "Spotify collection: {} liked tracks ready to sync",
        out.len()
    );
    Ok(fetcher::spotify::session::SavedTracks {
        tracks: out,
        unread,
        complete,
    })
}

/// Recursively collect `spotify:track:` uris from any `"uri"` fields in a JSON
/// context page (the shape varies), de-duplicating via `seen`.
fn collect_track_uris(
    value: &serde_json::Value,
    seen: &mut std::collections::HashSet<String>,
    out: &mut Vec<String>,
) {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::String(u)) = map.get("uri") {
                if u.starts_with("spotify:track:") && seen.insert(u.clone()) {
                    out.push(u.clone());
                }
            }
            for v in map.values() {
                collect_track_uris(v, seen, out);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_track_uris(v, seen, out);
            }
        }
        _ => {}
    }
}

/// Find the next-page url in a JSON context page, tolerating key naming.
fn find_next_page_url(value: &serde_json::Value) -> Option<String> {
    ["next_page_url", "nextPageUrl", "next"]
        .into_iter()
        .find_map(|key| {
            value
                .get(key)
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(String::from)
        })
}

/// Register [`liked_tracks`] as the fetcher's liked-songs provider so the
/// Liked Songs sync reads the whole collection natively instead of `/me/tracks`.
pub fn register_liked_provider() {
    fetcher::spotify::session::set_liked_provider(Box::new(|| Box::pin(liked_tracks())));
}

/// Register the native `librespot-metadata` (`spclient`) catalogue provider so
/// playlist, track, album, and artist reads bypass the rate-limited Web API.
pub fn register_catalogue_provider() {
    fetcher::spotify::webapi::set_catalogue_provider(std::sync::Arc::new(
        metadata::LibrespotCatalogueProvider,
    ));
}

/// Register all librespot-backed Spotify hooks (Web API token minter, native
/// Liked Songs collection, and native catalogue provider) with `fetcher`.
pub fn register_providers() {
    auth::register_token_minter();
    register_liked_provider();
    register_catalogue_provider();
}

/// Whether audio is downloaded from Spotify itself.
pub fn is_available() -> bool {
    config::Config::get().downloader.prefer_spotify_audio && auth::is_connected()
}

/// What Spotify's search has for a track. Empty when Spotify is off, or doesn't answer.
pub(crate) async fn search_versions(track: &Track) -> Vec<Track> {
    if !is_available() {
        return Vec::new();
    }
    find(track).await.unwrap_or_else(|e| {
        tracing::warn!("Spotify search failed for {}: {e}", track.display());
        Vec::new()
    })
}

/// The first results of Spotify's search for a track.
pub async fn find(track: &Track) -> SoundomeResult<Vec<Track>> {
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(15);
    let artist = track.artists.first().map_or("", |a| a.name.as_str());
    // Signs like "&" and "-" make it answer with something else altogether.
    let query = format!("{artist} {}", track.title)
        .split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    tokio::time::timeout(LIMIT, search_tracks(&query))
        .await
        .unwrap_or_else(|_| Err(Error::Custom("no answer in time".to_string())))
}

/// Search over the librespot session, like the catalogue reads: the Web API's search
/// refuses most requests.
async fn search_tracks(query: &str) -> SoundomeResult<Vec<Track>> {
    use fetcher::spotify::webapi::SpotifyCatalogueProvider;
    /// The right one is at the top, or not there.
    const RESULTS: usize = 5;

    let words: String = query
        .bytes()
        .map(|b| match b {
            b' ' => "+".to_string(),
            b if b.is_ascii_alphanumeric() => char::from(b).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect();
    let session = auth::session().await?;
    let context = session
        .spclient()
        .get_context(&format!("spotify:search:{words}"))
        .await
        .map_err(|e| Error::Custom(format!("Spotify search failed: {e}")))?;

    let mut found = Vec::new();
    let uris = context.pages.iter().flat_map(|page| &page.tracks);
    for id in uris
        .filter_map(|t| t.uri().strip_prefix("spotify:track:"))
        .take(RESULTS)
    {
        found.push(
            metadata::LibrespotCatalogueProvider
                .get_track(id, ReferenceType::Provider)
                .await?,
        );
    }
    Ok(found)
}

#[async_trait]
impl Provider for Spotify {
    /// The provider *is* the Spotify track: no matching is needed, so this just
    /// echoes the source as a Spotify provider reference.
    async fn search(&self, track: &Track) -> SoundomeResult<Reference> {
        let source = track
            .get_source()
            .ok_or_else(|| Error::Custom("track source not defined".to_string()))?;

        Ok(Reference {
            id: None,
            ref_type: ReferenceType::Provider,
            platform: Platform::Spotify,
            external_id: source.external_id.clone(),
            external_url: source.external_url.clone(),
        })
    }

    async fn download(
        &mut self,
        url: &str,
        file_name: &str,
        base_library_dir: PathBuf,
    ) -> SoundomeResult<PathBuf> {
        let track_id = extract_track_id(url)?;
        let canonical = format!("https://open.spotify.com/track/{track_id}");
        spotirip::download(&canonical, file_name, &base_library_dir).await
    }

    fn is_valid_url(url: &str) -> bool {
        url.contains("open.spotify.com/track/")
    }
}

#[cfg(test)]
mod tests {
    use super::extract_track_id;

    #[test]
    fn extracts_id_from_url_uri_and_bare() {
        let id = "3vJQ0UFRHmNpZK8h7UmU1S";
        assert_eq!(
            extract_track_id(&format!("https://open.spotify.com/track/{id}?si=abc")).unwrap(),
            id
        );
        assert_eq!(
            extract_track_id(&format!("https://open.spotify.com/track/{id}")).unwrap(),
            id
        );
        assert_eq!(
            extract_track_id(&format!("spotify:track:{id}")).unwrap(),
            id
        );
        assert_eq!(extract_track_id(id).unwrap(), id);
        assert!(extract_track_id("https://example.com/foo").is_err());
    }
}
