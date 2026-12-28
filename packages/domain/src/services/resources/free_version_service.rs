//! The artist's own free downloads of SoundCloud tracks, and what the user made of them.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use config::Config;
use diesel::SqliteConnection;
use shared::{
    models::{Platform, Rating, Reference, ReferenceType, Track},
    types::SoundomeResult,
};

use crate::{
    ports::repositories::{FreeVersion, FreeVersionRepository, TrackRepository},
    services::sound,
};

pub struct FreeVersionService {
    repo: Arc<dyn FreeVersionRepository>,
    track_repo: Arc<dyn TrackRepository>,
}

/// A better file that waits for an answer.
pub struct Offer {
    /// As it is in the library.
    pub track: Track,
    /// The same track with the other file.
    pub version: Track,
    pub same_recording: bool,
    pub url: String,
}

impl FreeVersionService {
    pub fn new(repo: Arc<dyn FreeVersionRepository>, track_repo: Arc<dyn TrackRepository>) -> Self {
        Self { repo, track_repo }
    }

    /// Where files wait for an answer.
    pub fn dir() -> PathBuf {
        let temp = PathBuf::from(&Config::get().general.temp_download_dir).join("free-versions");
        std::path::absolute(&temp).unwrap_or(temp)
    }

    /// Library tracks that are due for a look, with their SoundCloud ids.
    pub fn unchecked(
        &self,
        conn: &mut SqliteConnection,
        limit: usize,
    ) -> SoundomeResult<Vec<(i32, String)>> {
        self.repo.unchecked(conn, limit as i32)
    }

    pub fn note(
        &self,
        conn: &mut SqliteConnection,
        track_id: i32,
        outcome: &str,
        url: Option<&str>,
    ) -> SoundomeResult<()> {
        let version = FreeVersion::without_file(track_id, outcome, url.map(str::to_string));
        self.repo.save(conn, &version)
    }

    pub fn offer(
        &self,
        conn: &mut SqliteConnection,
        track_id: i32,
        url: &str,
        file: &Path,
        same_recording: bool,
    ) -> SoundomeResult<()> {
        self.repo.save(
            conn,
            &FreeVersion {
                track_id,
                outcome: FreeVersion::OFFERED.to_string(),
                url: Some(url.to_string()),
                file_name: file.file_name().map(|n| n.to_string_lossy().into_owned()),
                same_recording,
            },
        )
    }

    /// The offer for this track, when it is still waiting for an answer.
    pub fn get(&self, conn: &mut SqliteConnection, track_id: i32) -> SoundomeResult<Option<Offer>> {
        let found = self.repo.get(conn, track_id)?;
        let Some(version) = found.filter(|v| v.outcome == FreeVersion::OFFERED) else {
            return Ok(None);
        };
        Ok(self.with_track(conn, version))
    }

    /// Everything that waits for an answer.
    pub fn offers(&self, conn: &mut SqliteConnection) -> SoundomeResult<Vec<Offer>> {
        let disliked: HashSet<i32> = self
            .track_repo
            .get_ratings(conn)?
            .into_iter()
            .filter(|(_, rating)| *rating == Rating::Disliked)
            .map(|(id, _)| id)
            .collect();
        let offered = self.repo.offered(conn)?;
        let offers: Vec<Offer> = offered
            .into_iter()
            .filter(|version| !disliked.contains(&version.track_id))
            .filter_map(|version| self.with_track(conn, version))
            .collect();
        let files: Vec<&Track> = offers.iter().flat_map(|o| [&o.track, &o.version]).collect();
        sound::measure_all(&files);
        Ok(offers)
    }

    fn with_track(&self, conn: &mut SqliteConnection, found: FreeVersion) -> Option<Offer> {
        let file = Self::dir().join(found.file_name?);
        let track = self.track_repo.get_by_id(conn, found.track_id).ok()?;
        if track.needs_validation || !file.is_file() {
            return None;
        }
        let url = found.url?;
        Some(Offer {
            version: version_of(&track, &file, &url),
            track,
            same_recording: found.same_recording,
            url,
        })
    }

    /// Delete files nobody can be asked about anymore: their track is gone, or it was
    /// answered.
    pub fn sweep(&self, conn: &mut SqliteConnection) -> SoundomeResult<()> {
        let Ok(files) = std::fs::read_dir(Self::dir()) else {
            return Ok(());
        };
        let offered = self.repo.offered(conn)?;
        let waiting: HashSet<String> = offered.into_iter().filter_map(|v| v.file_name).collect();
        for file in files.flatten() {
            if !waiting.contains(file.file_name().to_string_lossy().as_ref()) {
                std::fs::remove_file(file.path())?;
            }
        }
        Ok(())
    }
}

impl Offer {
    /// Whether nothing speaks for the file in the library: the version is the same
    /// recording, and doesn't lack any of its high tones.
    pub fn is_certain(&self) -> bool {
        let highest = |track| sound::measure(track).map(|s| s.highest_hz);
        self.same_recording
            && matches!(
                (highest(&self.track), highest(&self.version)),
                (Some(yours), Some(theirs)) if theirs >= yours
            )
    }
}

/// The track as it would be with this file.
pub(crate) fn version_of(track: &Track, file: &Path, url: &str) -> Track {
    let mut version = track.clone();
    version.file_path = Some(file.to_path_buf());
    version.duration = Track::probe_audio_duration(file).or(track.duration);
    version.references = track
        .references
        .iter()
        .find(|r| r.ref_type == ReferenceType::Source)
        .cloned()
        .into_iter()
        .collect();
    version.references.push(Reference {
        id: None,
        ref_type: ReferenceType::Provider,
        platform: Platform::Hypeddit,
        external_id: None,
        external_url: Some(url.to_string()),
    });
    version
}
