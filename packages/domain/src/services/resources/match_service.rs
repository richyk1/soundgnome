//! Saved metadata matches for tracks waiting in Review.

use std::{collections::HashMap, sync::Arc};

use diesel::SqliteConnection;
use sha2::{Digest, Sha256};
use shared::{models::Track, types::SoundomeResult};
use tagger::enricher::{self, CandidateSearch, MatchCandidate};

use crate::{
    ports::repositories::{MatchCacheEntry, MatchCacheRepository, ReviewGroup, TrackRepository},
    services::download_service::stored_fingerprint,
};

pub struct MatchService {
    match_repo: Arc<dyn MatchCacheRepository>,
    track_repo: Arc<dyn TrackRepository>,
}

/// Search for a track by its audio. Finds nothing without a fingerprint or an
/// AcoustID key.
pub async fn search_by_sound(track: &Track) -> CandidateSearch {
    let fingerprint = enricher::recognizes_sound()
        .then(|| stored_fingerprint(track))
        .flatten();
    let duration = track
        .duration
        .or_else(|| Track::probe_audio_duration(track.file_path.as_deref()?));
    match (fingerprint, duration) {
        (Some(fingerprint), Some(duration)) => {
            enricher::get_candidates_by_sound(&fingerprint, duration, track).await
        }
        _ => CandidateSearch {
            candidates: Vec::new(),
            complete: true,
        },
    }
}

/// Search for a track by its audio and by its artist and title.
pub async fn search(track: &Track) -> CandidateSearch {
    let by_sound = search_by_sound(track).await;
    let by_name = enricher::get_candidates_for_track(track).await;

    let mut candidates = by_sound.candidates;
    let recording =
        |c: &MatchCandidate| c.track.get_metadata().and_then(|r| r.external_url.clone());
    let heard = candidates.first().and_then(recording);
    candidates.extend(
        by_name
            .candidates
            .into_iter()
            .filter(|c| heard.is_none() || recording(c) != heard),
    );
    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
    CandidateSearch {
        candidates,
        complete: by_sound.complete && by_name.complete,
    }
}

/// Fingerprint of everything a lookup's result depends on: what is searched for
/// and scored against, and where.
fn lookup_key(track: &Track) -> SoundomeResult<String> {
    // Queries don't guarantee an order.
    let mut artists: Vec<&str> = track.artists.iter().map(|a| a.name.as_str()).collect();
    artists.sort_unstable();
    let inputs = serde_json::to_vec(&(
        &track.title,
        artists,
        track.album.as_ref().map(|a| &a.title),
        &track.date,
        track.duration,
        track.track_number,
        enricher::provider_names(),
        enricher::recognizes_sound(),
    ))?;
    Ok(format!("{:x}", Sha256::digest(inputs)))
}

impl MatchService {
    pub fn new(
        match_repo: Arc<dyn MatchCacheRepository>,
        track_repo: Arc<dyn TrackRepository>,
    ) -> Self {
        Self {
            match_repo,
            track_repo,
        }
    }

    /// Saved matches by track id. Tracks never looked up, or changed since, are absent.
    pub fn saved(
        &self,
        conn: &mut SqliteConnection,
        tracks: &[Track],
    ) -> SoundomeResult<HashMap<i32, Vec<MatchCandidate>>> {
        let mut keys = HashMap::with_capacity(tracks.len());
        for track in tracks {
            if let Some(id) = track.id {
                keys.insert(id, lookup_key(track)?);
            }
        }
        let ids: Vec<i32> = keys.keys().copied().collect();
        Ok(self
            .match_repo
            .get(conn, &ids)?
            .into_iter()
            .filter(|entry| keys.get(&entry.track_id) == Some(&entry.lookup_key))
            .filter_map(|entry| {
                // Written by a version with other fields: look it up again.
                let candidates = serde_json::from_str(&entry.candidates).ok()?;
                Some((entry.track_id, candidates))
            })
            .collect())
    }

    pub fn save(
        &self,
        conn: &mut SqliteConnection,
        track: &Track,
        candidates: &[MatchCandidate],
    ) -> SoundomeResult<()> {
        let Some(track_id) = track.id else {
            return Ok(());
        };
        self.match_repo.save(
            conn,
            &MatchCacheEntry {
                track_id,
                lookup_key: lookup_key(track)?,
                candidates: serde_json::to_string(candidates)?,
            },
        )
    }

    /// Drop saved matches, so the tracks are looked up again.
    pub fn forget(&self, conn: &mut SqliteConnection, track_ids: &[i32]) -> SoundomeResult<()> {
        self.match_repo.delete(conn, track_ids)
    }

    /// Drop matches of tracks no longer waiting in Review.
    pub fn forget_resolved(&self, conn: &mut SqliteConnection) -> SoundomeResult<usize> {
        self.match_repo.delete_resolved(conn)
    }

    /// A lookup found matches for a track that had none.
    pub fn promote(&self, conn: &mut SqliteConnection, track_id: i32) -> SoundomeResult<()> {
        self.track_repo.promote_to_possible_match(conn, track_id)
    }

    /// Number of tracks filed as "no match" that are still to be checked by sound.
    pub fn count_unchecked(&self, conn: &mut SqliteConnection) -> SoundomeResult<i64> {
        if !enricher::recognizes_sound() {
            return Ok(0);
        }
        self.match_repo.count_unchecked_no_match(conn)
    }

    /// Tracks of a group with no saved result, among those a lookup is useful for.
    pub fn unsaved(
        &self,
        conn: &mut SqliteConnection,
        group: ReviewGroup,
    ) -> SoundomeResult<Vec<Track>> {
        let mut tracks = self
            .track_repo
            .get_pending_page(conn, group, None, None, i64::MAX)?
            .items;
        tracks.retain(|t| {
            matches!(
                t.validation_reason.as_deref(),
                Some(ReviewGroup::PARTIAL_MATCH | ReviewGroup::NO_MATCH)
            )
        });
        let saved = self.saved(conn, &tracks)?;
        tracks.retain(|t| t.id.is_some_and(|id| !saved.contains_key(&id)));
        Ok(tracks)
    }
}
