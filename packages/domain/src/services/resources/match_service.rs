//! Saved metadata matches for tracks waiting in Review.

use std::{collections::HashMap, sync::Arc};

use diesel::SqliteConnection;
use sha2::{Digest, Sha256};
use shared::{models::Track, types::SoundomeResult};
use tagger::enricher::{self, MatchCandidate};

use crate::ports::repositories::{
    MatchCacheEntry, MatchCacheRepository, ReviewGroup, TrackRepository,
};

pub struct MatchService {
    match_repo: Arc<dyn MatchCacheRepository>,
    track_repo: Arc<dyn TrackRepository>,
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

    /// Tracks in Review that would show a match but have none saved.
    pub fn unsaved(&self, conn: &mut SqliteConnection) -> SoundomeResult<Vec<Track>> {
        let mut tracks = self
            .track_repo
            .get_pending_page(conn, ReviewGroup::Possible, None, 0, i64::MAX)?
            .items;
        tracks.retain(|t| t.validation_reason.as_deref() == Some("metadata_partial_match"));
        let saved = self.saved(conn, &tracks)?;
        tracks.retain(|t| t.id.is_some_and(|id| !saved.contains_key(&id)));
        Ok(tracks)
    }
}
