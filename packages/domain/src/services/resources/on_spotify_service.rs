//! Finds tracks in review that came from somewhere else on Spotify, by their sound: titles
//! of uploads are too messy to go by. Spotify has better audio, and the right details.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
};

use diesel::SqliteConnection;
use shared::{errors::Error, models::Track, types::SoundomeResult};

use crate::{
    ports::repositories::{
        OnSpotifyRepository, QueuedSong, SpotifyQueueRepository, TrackRepository,
    },
    services::{
        download_service::{fingerprint_of, matched_overlap_secs},
        match_service::{is_other_version, words, NOISE, UPLOAD_NOTES, VERSIONS},
    },
};

/// Results to compare by sound. The right one is at the top, or not there.
const COMPARED: usize = 2;
/// A video can have an intro, or its sound cut short.
const LENGTH_DIFF_SECS: i32 = 15;
/// Of the half minute that Spotify lets anyone hear.
const HEARD_SECS: f32 = 20.0;
/// The clip can come from late in the song.
const LISTEN_SECS: u32 = 15 * 60;

pub struct OnSpotifyService {
    repo: Arc<dyn OnSpotifyRepository>,
    track_repo: Arc<dyn TrackRepository + Send + Sync>,
    queue: Arc<dyn SpotifyQueueRepository + Send + Sync>,
}

impl OnSpotifyService {
    pub fn new(
        repo: Arc<dyn OnSpotifyRepository>,
        track_repo: Arc<dyn TrackRepository + Send + Sync>,
        queue: Arc<dyn SpotifyQueueRepository + Send + Sync>,
    ) -> Self {
        Self {
            repo,
            track_repo,
            queue,
        }
    }

    /// The next track in review to look for, without those in `skip`.
    pub fn next(
        &self,
        conn: &mut SqliteConnection,
        skip: &HashSet<i32>,
    ) -> SoundomeResult<Option<Track>> {
        let unchecked = self.repo.unchecked(conn)?;
        match unchecked.into_iter().find(|id| !skip.contains(id)) {
            Some(id) => self.track_repo.get_by_id(conn, id).map(Some),
            None => Ok(None),
        }
    }

    /// Look for a track, and have its better audio wait until the user keeps it.
    pub async fn look(&self, conn: &mut SqliteConnection, track: &Track) -> SoundomeResult<()> {
        let (Some(id), Some(file)) = (track.id, &track.file_path) else {
            return Ok(());
        };
        let mut found = find(track, file).await?;
        let url = found.as_ref().and_then(|t| t.get_provider()?.external_url);
        if let Some(url) = url {
            // Here already, or on its way.
            if self.track_repo.get_by_url(conn, &url).is_ok() || self.queue.waits(conn, &url)? {
                found = None;
            } else {
                tracing::info!("{} is on Spotify: {url}", track.display());
                self.queue.add(
                    conn,
                    &QueuedSong {
                        id: None,
                        url,
                        title: track.display(),
                        rank: QueuedSong::NEW,
                        track_id: Some(id),
                        playlist_id: None,
                        position: None,
                        tries: 0,
                    },
                )?;
            }
        }
        let found = found.map(|t| serde_json::to_string(&t)).transpose()?;
        self.repo.save(conn, id, found.as_deref())
    }

    /// What was found of these tracks, by track id.
    pub fn found(
        &self,
        conn: &mut SqliteConnection,
        ids: &[i32],
    ) -> SoundomeResult<HashMap<i32, Track>> {
        let found = self.repo.found(conn, ids)?;
        Ok(found
            .into_iter()
            .filter_map(|(id, track)| Some((id, serde_json::from_str(&track).ok()?)))
            .collect())
    }
}

/// The same recording on Spotify, if it has it.
async fn find(track: &Track, file: &Path) -> SoundomeResult<Option<Track>> {
    let mut wanted = track.clone();
    wanted.title = plain_title(&track.title);
    let ours = words(&track.title);
    let fits = |found: &Track| {
        let theirs: HashSet<String> = words(&found.title)
            .into_iter()
            .filter(|w| !NOISE.contains(&w.as_str()))
            .collect();
        let shared = theirs.intersection(&ours).count();
        let close = match (track.duration, found.duration) {
            (Some(a), Some(b)) => (a - b).abs() <= LENGTH_DIFF_SECS,
            _ => true,
        };
        shared * 2 >= theirs.len().max(1) && close && !is_other_version(track, found)
    };
    let mut found = Vec::new();
    // Without its uploader if need be, who is often a fan or a label.
    let named = wanted.title.contains(" - ") || wanted.title.contains(" – ");
    for by_uploader in [true, false] {
        if by_uploader && (named || wanted.artists.is_empty()) {
            continue;
        }
        if !by_uploader {
            wanted.artists.clear();
        }
        found = downloader::spotify::find(&wanted).await?;
        found.retain(fits);
        if !found.is_empty() {
            break;
        }
    }
    let mut print = None;
    for candidate in found.into_iter().take(COMPARED) {
        let Some(url) = candidate.get_provider().and_then(|p| p.external_url) else {
            continue;
        };
        let clip = match downloader::samples::version(&url).await {
            Ok(clip) => clip,
            Err(e) => {
                tracing::debug!("No clip of {url}: {e}");
                continue;
            }
        };
        // Takes seconds, and other lookups share this thread.
        let (file, known) = (file.to_path_buf(), print.take());
        let listened = tokio::task::spawn_blocking(move || {
            let print = known.map_or_else(|| fingerprint_of(&file, LISTEN_SECS), Ok)?;
            let heard = matched_overlap_secs(&print, &fingerprint_of(&clip, LISTEN_SECS)?);
            Ok::<_, Error>((print, heard))
        });
        let (known, heard) = listened
            .await
            .map_err(|e| Error::Internal(e.to_string()))??;
        print = Some(known);
        if heard >= HEARD_SECS {
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}

/// The title without what is only about the upload.
fn plain_title(title: &str) -> String {
    let mut plain = String::new();
    for (i, piece) in title.split(['(', ')', '[', ']', '|']).enumerate() {
        let said = words(piece);
        let has = |any: &[&str]| any.iter().any(|w| said.contains(*w));
        if i == 0 || !has(UPLOAD_NOTES) || has(VERSIONS) {
            plain.push(' ');
            plain.push_str(piece);
        }
    }
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::plain_title;

    #[test]
    fn a_title_loses_what_is_about_the_upload() {
        let plain = |title, expected: &str| assert_eq!(plain_title(title), expected);
        plain("Artist - Song [OFFICIAL VISUALIZER]", "Artist - Song");
        plain("Song (Prod By Someone) [Official Audio w/ Lyrics]", "Song");
        plain("Song (Someone Remix) (FREE DOWNLOAD)", "Song Someone Remix");
        plain("Song [Free Edit]", "Song Free Edit");
    }
}
