//! AcoustID acoustic-fingerprint metadata lookup.
//!
//! Takes a raw Chromaprint fingerprint (already computed by Soundome for
//! acoustic deduplication), submits it to `https://api.acoustid.org/v2/lookup`,
//! and resolves any high-confidence MusicBrainz Recording ID returned.

use std::collections::HashSet;
use std::sync::OnceLock;
use std::time::Duration;

use base64::Engine as _;
use config::Config;
use rusty_chromaprint::{Configuration, FingerprintCompressor};
use serde::Deserialize;
use shared::errors::Error;
use shared::http::HttpClientBuilder;
use shared::models::Track;
use shared::types::SoundomeResult;
use shared::utils::enums::Match;

use super::musicbrainz::MusicBrainz;

const ACOUSTID_LOOKUP_URL: &str = "https://api.acoustid.org/v2/lookup";
/// AcoustID allows up to 3 requests/second per application key.
const ACOUSTID_MIN_INTERVAL: Duration = Duration::from_millis(350);
/// Minimum AcoustID confidence score required to trust the acoustic match.
const ACOUSTID_MIN_CONFIDENCE: f64 = 0.90;
/// Maximum duration discrepancy (in seconds) tolerated when both durations are known.
const ACOUSTID_MAX_DURATION_DIFF_SECS: i32 = 8;
/// Least the names have to agree for a match to be filed without asking.
const MIN_AGREEMENT: f64 = 0.6;

static ACOUSTID_RATE_LIMIT: OnceLock<tokio::sync::Mutex<Option<tokio::time::Instant>>> =
    OnceLock::new();

async fn throttle_acoustid() {
    let mutex = ACOUSTID_RATE_LIMIT.get_or_init(|| tokio::sync::Mutex::new(None));
    let mut last = mutex.lock().await;
    if let Some(prev) = *last {
        let elapsed = prev.elapsed();
        if elapsed < ACOUSTID_MIN_INTERVAL {
            tokio::time::sleep(ACOUSTID_MIN_INTERVAL - elapsed).await;
        }
    }
    *last = Some(tokio::time::Instant::now());
}

#[derive(Debug, Deserialize)]
struct AcoustIdResponse {
    status: String,
    #[serde(default)]
    results: Vec<AcoustIdResult>,
    error: Option<AcoustIdError>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdError {
    message: String,
}

#[derive(Debug, Deserialize)]
struct AcoustIdResult {
    #[serde(default)]
    score: f64,
    #[serde(default)]
    recordings: Vec<AcoustIdRecording>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdRecording {
    id: String,
    /// Missing when the recording no longer exists.
    title: Option<String>,
    duration: Option<f64>,
    #[serde(default)]
    artists: Vec<AcoustIdArtist>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdArtist {
    name: String,
}

/// A recording AcoustID recognized.
struct Recognized {
    mbid: String,
    /// How sure AcoustID is that the audio is the same (0 to 1).
    confidence: f64,
    /// How much of the recording's artist and title the track's own details mention
    /// (0 to 1). A mashup sounds like the song it is built on without being it.
    agreement: f64,
}

pub fn is_enabled() -> bool {
    api_key().is_some()
}

fn api_key() -> Option<String> {
    Config::get()
        .tagger
        .acoustid_api_key
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(str::to_string)
}

fn words(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Everything the track says about itself. Uploads often have the artist in the
/// title and the uploader as artist, so the two are not told apart.
fn track_words(track: &Track) -> HashSet<String> {
    let mut all = words(&track.title);
    for artist in &track.artists {
        all.extend(words(&artist.name));
    }
    all
}

fn agreement(mine: &HashSet<String>, recording: &AcoustIdRecording) -> f64 {
    let share = |theirs: HashSet<String>| {
        if theirs.is_empty() {
            return 0.0;
        }
        theirs.intersection(mine).count() as f64 / theirs.len() as f64
    };
    let artists = recording.artists.iter().flat_map(|a| words(&a.name));
    (share(words(recording.title.as_deref().unwrap_or(""))) + share(artists.collect())) / 2.0
}

/// One fingerprint can be linked to several recordings, sometimes by mistake, so
/// the one named most like the track wins over the one listed first.
fn pick(
    results: Vec<AcoustIdResult>,
    mine: &HashSet<String>,
    duration_secs: i32,
) -> Option<Recognized> {
    let gap = |r: &AcoustIdRecording| {
        r.duration
            .map_or(f64::MAX, |d| (d - f64::from(duration_secs)).abs())
    };
    results
        .into_iter()
        .filter(|r| r.score >= ACOUSTID_MIN_CONFIDENCE)
        .flat_map(|r| r.recordings.into_iter().map(move |rec| (r.score, rec)))
        .filter(|(_, rec)| rec.title.is_some())
        .map(|(score, rec)| (agreement(mine, &rec), gap(&rec), score, rec))
        .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.total_cmp(&a.1)))
        .map(|(agreement, _, confidence, rec)| Recognized {
            mbid: rec.id,
            confidence,
            agreement,
        })
}

fn failed(e: impl std::fmt::Display) -> Error {
    Error::Network(format!("AcoustID: {e}"))
}

async fn recognize(
    raw_fp: &[u32],
    duration_secs: i32,
    track: &Track,
) -> SoundomeResult<Option<Recognized>> {
    let Some(api_key) = api_key() else {
        return Ok(None);
    };
    if raw_fp.is_empty() || duration_secs <= 0 {
        return Ok(None);
    }

    let config = Configuration::preset_test2();
    let compressed = FingerprintCompressor::from(&config).compress(raw_fp);
    let encoded_fp = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(compressed);
    let client = HttpClientBuilder::get_reqwest_client()?;

    throttle_acoustid().await;

    let duration = duration_secs.to_string();
    let response = client
        .post(ACOUSTID_LOOKUP_URL)
        .form(&[
            ("client", api_key.as_str()),
            ("meta", "recordings"),
            ("duration", duration.as_str()),
            ("fingerprint", encoded_fp.as_str()),
        ])
        .send()
        .await
        .map_err(failed)?;
    // Errors come with a status code and a JSON body that says what is wrong.
    let payload: AcoustIdResponse = response.json().await.map_err(failed)?;
    if payload.status != "ok" {
        let reason = payload.error.map(|e| e.message).unwrap_or(payload.status);
        return Err(failed(reason));
    }
    Ok(pick(payload.results, &track_words(track), duration_secs))
}

async fn fetch(recognized: &Recognized, track: &Track) -> SoundomeResult<Option<Track>> {
    let preferred_album = track.album.as_ref().map(|a| a.title.as_str());
    MusicBrainz::new()
        .fetch_recording_by_id(&recognized.mbid, preferred_album)
        .await
}

/// The recording a track's audio belongs to, with a score to rank it by, for the
/// user to accept or not.
pub async fn candidate_by_sound(
    raw_fp: &[u32],
    duration_secs: i32,
    track: &Track,
) -> SoundomeResult<Option<(Track, f64)>> {
    let Some(recognized) = recognize(raw_fp, duration_secs, track).await? else {
        return Ok(None);
    };
    let score = recognized.confidence * (0.5 + recognized.agreement / 2.0);
    Ok(fetch(&recognized, track).await?.map(|found| (found, score)))
}

/// Look up a track by its raw Chromaprint fingerprint and duration (seconds).
/// Returns `Match::Exact` only when AcoustID reports high confidence (`>= 0.90`),
/// MusicBrainz resolves the recording, and basic sanity checks (artist and title,
/// duration, version qualifiers) pass.
pub async fn lookup_by_fingerprint(
    raw_fp: &[u32],
    duration_secs: i32,
    track: &Track,
) -> Match<Track> {
    let found = async {
        let Some(recognized) = recognize(raw_fp, duration_secs, track).await? else {
            return Ok(None);
        };
        let mb_track = fetch(&recognized, track).await?;
        Ok::<_, Error>(mb_track.map(|t| (recognized, t)))
    };
    let (recognized, mb_track) = match found.await {
        Ok(Some(found)) => found,
        Ok(None) => return Match::None,
        Err(e) => {
            tracing::warn!("Lookup by sound failed for '{}': {e}", track.title);
            return Match::None;
        }
    };

    // An acoustic hit alone isn't enough to file a track without asking.
    let doubt = if recognized.agreement < MIN_AGREEMENT {
        Some("artist and title differ")
    } else if mb_track
        .duration
        .is_some_and(|d| (d - duration_secs).abs() > ACOUSTID_MAX_DURATION_DIFF_SECS)
    {
        Some("duration differs")
    } else if shared::models::version_qualifiers_conflict(&track.title, &mb_track.title) {
        Some("version qualifiers conflict")
    } else {
        None
    };
    tracing::info!(
        "AcoustID matched '{}' -> '{}' (mbid={}, confidence={:.2}){}",
        track.title,
        mb_track.title,
        recognized.mbid,
        recognized.confidence,
        doubt.map(|d| format!(", partial: {d}")).unwrap_or_default()
    );
    match doubt {
        Some(_) => Match::Partial(mb_track),
        None => Match::Exact(mb_track),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn results(json: &str) -> Vec<AcoustIdResult> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn prefers_the_recording_named_like_the_track() {
        let results = results(
            r#"[{"score": 0.98, "recordings": [
                {"id": "wrong", "title": "Nostalgia", "duration": 195, "artists": [{"name": "IGOR"}]},
                {"id": "right", "title": "NEW MAGIC WAND", "duration": 195.3, "artists": [{"name": "Tyler, the Creator"}]}
            ]}]"#,
        );
        let found = pick(
            results,
            &words("Some Uploader Tyler, The Creator - New Magic Wand"),
            195,
        )
        .unwrap();
        assert_eq!(found.mbid, "right");
        assert_eq!(found.agreement, 1.0);
    }

    #[test]
    fn unrelated_names_agree_too_little_to_be_exact() {
        let results = results(
            r#"[{"score": 0.99, "recordings": [
                {"id": "x", "title": "Six Feet Under", "artists": [{"name": "Vane"}]}
            ]}, {"score": 0.4, "recordings": [
                {"id": "low", "title": "Miss Me", "artists": [{"name": "trxndsetter"}]}
            ]}]"#,
        );
        let found = pick(results, &words("trxndsetter Miss Me"), 187).unwrap();
        assert_eq!(found.mbid, "x");
        assert!(found.agreement < MIN_AGREEMENT);
    }

    #[test]
    fn a_fingerprint_without_recordings_is_no_match() {
        let results = results(r#"[{"score": 0.99}, {"score": 0.98, "recordings": [{"id": "x"}]}]"#);
        assert!(pick(results, &words("a b"), 100).is_none());
    }
}
