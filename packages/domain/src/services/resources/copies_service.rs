//! Songs that are there more than once.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use diesel::SqliteConnection;
use shared::{
    models::{DataQualityEntityType, Platform, Reference, ReferenceType, Track},
    types::SoundomeResult,
    utils::string::normalize_string,
};

use crate::{
    ports::repositories::TrackRepository,
    services::{
        data_quality_service::DataQualityService,
        download_service::{remembered_overlap_secs, same_recordings, stored_fingerprint, uf_find},
        sound,
    },
};

pub struct CopiesService {
    track_repo: Arc<dyn TrackRepository>,
    data_quality_service: Arc<DataQualityService>,
}

pub fn spotify_url(id: &str) -> String {
    format!("https://open.spotify.com/track/{id}")
}

pub fn spotify_reference(id: &str) -> Reference {
    Reference {
        id: None,
        ref_type: ReferenceType::Metadata,
        platform: Platform::Spotify,
        external_id: Some(id.to_string()),
        external_url: Some(spotify_url(id)),
    }
}

/// As alike as an import requires before it takes two tracks for one song.
const SAME_DETAILS: f64 = 0.8;

impl CopiesService {
    pub fn new(
        track_repo: Arc<dyn TrackRepository>,
        data_quality_service: Arc<DataQualityService>,
    ) -> Self {
        Self {
            track_repo,
            data_quality_service,
        }
    }

    /// Every song with more than one entry, in the library or in Review, best copy
    /// first. Leaves out what the user wants to keep twice.
    pub fn find(&self, conn: &mut SqliteConnection) -> SoundomeResult<Vec<Vec<Track>>> {
        let mut tracks = self.track_repo.get_all(conn)?;
        tracks.retain(|t| t.file_path.as_ref().is_some_and(|p| p.exists()));
        let ignored: HashSet<(i32, i32)> = self
            .data_quality_service
            .list_ignored_duplicates(conn, DataQualityEntityType::Track)?
            .into_iter()
            .map(|pair| (pair.id_a, pair.id_b))
            .collect();
        let kept_apart = |a: &Track, b: &Track| {
            let (a, b) = (a.id.unwrap_or(0), b.id.unwrap_or(0));
            ignored.contains(&(a.min(b), a.max(b)))
        };

        let mut parent: Vec<usize> = (0..tracks.len()).collect();
        let mut join = |i: usize, j: usize| {
            if !kept_apart(&tracks[i], &tracks[j]) {
                let (a, b) = (uf_find(&mut parent, i), uf_find(&mut parent, j));
                parent[a] = b;
            }
        };

        let prints: Vec<Option<Vec<u32>>> = tracks.iter().map(stored_fingerprint).collect();
        for (i, j) in same_recordings(&tracks, &prints) {
            join(i, j);
        }

        // One release, by the link it came from or by its tags.
        let mut releases: HashMap<String, usize> = HashMap::new();
        for (i, track) in tracks.iter().enumerate() {
            let links = track
                .references
                .iter()
                .filter_map(|r| r.external_url.as_deref())
                .filter(|url| url.starts_with("https://open.spotify.com/track/"))
                .map(str::to_string);
            let tagged = sound::origin(track).spotify_id.as_deref().map(spotify_url);
            let ids: HashSet<String> = links.chain(tagged).collect();
            for id in ids {
                let first = *releases.entry(id).or_insert(i);
                // The tags can be wrong: a remix filed as the original is no copy of it.
                if first != i && same_song(&tracks[first], &tracks[i], &prints[first], &prints[i]) {
                    join(first, i);
                }
            }
        }

        // The same song by its details. Only tracks with a word of an artist's name in
        // common are compared; comparing every pair takes ten times as long.
        let mut by_word: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, track) in tracks.iter().enumerate() {
            let words: HashSet<String> = track
                .artists
                .iter()
                .flat_map(|a| {
                    normalize_string(&a.name)
                        .split(|c: char| !c.is_alphanumeric())
                        .map(str::to_string)
                        .collect::<Vec<_>>()
                })
                .filter(|word| !word.is_empty())
                .collect();
            for word in words {
                by_word.entry(word).or_default().push(i);
            }
        }
        let mut compared = HashSet::new();
        for members in by_word.values() {
            for (at, &i) in members.iter().enumerate() {
                for &j in &members[at + 1..] {
                    let same_length = match (tracks[i].duration, tracks[j].duration) {
                        (Some(a), Some(b)) => (a - b).abs() <= 8,
                        _ => false,
                    };
                    if same_length
                        && compared.insert((i, j))
                        && tracks[i].compare(&tracks[j]) >= SAME_DETAILS
                        && sounds_alike(&prints[i], &prints[j]).unwrap_or(true)
                    {
                        join(i, j);
                    }
                }
            }
        }

        let mut groups: HashMap<usize, Vec<Track>> = HashMap::new();
        for (i, track) in tracks.into_iter().enumerate() {
            groups
                .entry(uf_find(&mut parent, i))
                .or_default()
                .push(track);
        }
        let mut groups: Vec<Vec<Track>> = groups.into_values().filter(|g| g.len() > 1).collect();
        sound::measure_all(&groups.iter().flatten().collect::<Vec<_>>());
        for group in &mut groups {
            group.sort_by_key(|t| (t.needs_validation, t.id));
            let mut best = 0;
            for i in 1..group.len() {
                if sound::is_better(&group[best], &group[i]) {
                    best = i;
                }
            }
            let best = group.remove(best);
            group.retain(|other| !kept_apart(&best, other));
            group.insert(0, best);
        }
        groups.retain(|g| g.len() > 1);
        groups.sort_by_key(|g| g[0].id);
        Ok(groups)
    }

    /// Copies with the very same audio, the one with the best details first. Leaves out
    /// what the user wants to keep twice.
    pub fn identical(&self, conn: &mut SqliteConnection) -> SoundomeResult<Vec<Vec<Track>>> {
        let kept_apart: HashSet<i32> = self
            .data_quality_service
            .list_ignored_duplicates(conn, DataQualityEntityType::Track)?
            .into_iter()
            .flat_map(|pair| [pair.id_a, pair.id_b])
            .collect();
        let mut identical = Vec::new();
        for song in self.find(conn)? {
            let mut by_audio: HashMap<String, Vec<Track>> = HashMap::new();
            for track in song {
                if track.id.is_none_or(|id| kept_apart.contains(&id)) {
                    continue;
                }
                if let Some(digest) = track.file_path.as_deref().and_then(sound::audio_digest) {
                    by_audio.entry(digest).or_default().push(track);
                }
            }
            identical.extend(by_audio.into_values().filter(|same| same.len() > 1));
        }
        for same in &mut identical {
            same.sort_by_key(|t| (std::cmp::Reverse(known_details(t)), t.id));
        }
        Ok(identical)
    }

    /// Tracks that are waiting for the user to pick a copy.
    pub fn undecided(&self, conn: &mut SqliteConnection) -> SoundomeResult<HashSet<i32>> {
        Ok(self
            .find(conn)?
            .iter()
            .flatten()
            .filter_map(|t| t.id)
            .collect())
    }

    /// Link files to the Spotify release their tags name, so a playlist with that
    /// release finds them. Returns how many were linked.
    pub fn link_tagged(&self, conn: &mut SqliteConnection) -> SoundomeResult<usize> {
        let tracks = self.track_repo.get_all(conn)?;
        let mut known: HashSet<String> = tracks
            .iter()
            .flat_map(|t| &t.references)
            .filter_map(|r| r.external_url.clone())
            .collect();
        let mut linked = 0;
        for track in &tracks {
            let origin = sound::origin(track);
            let (Some(id), Some(track_id)) = (origin.spotify_id, track.id) else {
                continue;
            };
            if origin.secs.is_none_or(|secs| !sound::fits(track, secs))
                || !known.insert(spotify_url(&id))
            {
                continue;
            }
            self.track_repo
                .create_references(conn, track_id, &[spotify_reference(&id)])?;
            linked += 1;
        }
        Ok(linked)
    }
}

/// How much is known about a track: approved by the user, recognized, and the details
/// that are filled in.
fn known_details(track: &Track) -> (bool, bool, usize) {
    let recognized = track
        .references
        .iter()
        .any(|r| r.platform == Platform::MusicBrainz && r.external_url.is_some());
    let filled = [
        track.album.is_some(),
        track.date.is_some(),
        track.genre.is_some(),
        track.cover.is_some(),
        track.track_number.is_some(),
        track.label.is_some(),
    ];
    let filled = filled.into_iter().filter(|there| *there).count();
    (!track.needs_validation, recognized, filled)
}

/// Whether two recordings have a good part in common. `None` when that isn't known.
pub(crate) fn sounds_alike(a: &Option<Vec<u32>>, b: &Option<Vec<u32>>) -> Option<bool> {
    const SHARED_SECS: f32 = 45.0;
    let (Some(a), Some(b)) = (a, b) else {
        return None;
    };
    Some(remembered_overlap_secs(a, b) >= SHARED_SECS)
}

/// Whether two files of one release hold the same song. Another cut of it counts,
/// like the version in a music video; another song or a remix doesn't.
fn same_song(a: &Track, b: &Track, print_a: &Option<Vec<u32>>, print_b: &Option<Vec<u32>>) -> bool {
    match (a.duration, b.duration) {
        (Some(x), Some(y)) if (x - y).abs() <= 8 => true,
        _ => sounds_alike(print_a, print_b).unwrap_or(false),
    }
}
