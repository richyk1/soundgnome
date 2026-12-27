use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{reference::Platform, track::Track};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub id: Option<i32>,
    pub name: String,
    pub source: Platform,
    /// Display name or handle of the account that owns the playlist on its source platform.
    #[serde(default)]
    pub owner: Option<String>,
    pub source_url: Option<String>,
    pub cover: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistTrack {
    pub id: Option<i32>,
    pub track: Track,
    pub added_at: Option<DateTime<Utc>>,
    pub position: Option<u32>,
    /// Whether the source says a downloadable original exists for this track,
    /// when the source reports it at all.
    #[serde(default)]
    pub original_available: Option<bool>,
}

/// What a source lists for a playlist.
#[derive(Debug, Clone, Default)]
pub struct PlaylistListing {
    pub tracks: Vec<PlaylistTrack>,
    /// Links of tracks that are in the playlist, but couldn't be read this time.
    pub unread: Vec<String>,
    /// Whether that is the whole playlist. When it isn't, a track that is missing here
    /// can still be in it.
    pub complete: bool,
}

impl PlaylistListing {
    pub fn whole(tracks: Vec<PlaylistTrack>) -> Self {
        Self {
            tracks,
            unread: Vec::new(),
            complete: true,
        }
    }

    /// The links of everything that is known to be in the playlist.
    pub fn urls(&self) -> Vec<String> {
        self.tracks
            .iter()
            .filter_map(|pt| pt.track.get_source()?.external_url)
            .chain(self.unread.iter().cloned())
            .collect()
    }
}

/// A playlist listed by a connected account, whether or not it is in the library.
#[derive(Debug, Clone)]
pub struct AccountPlaylist {
    pub url: String,
    pub name: String,
    /// Who made it, when it is someone else's and the platform gives a readable name.
    pub owner: Option<String>,
    /// Made by the connected account, as opposed to saved or followed.
    pub own: bool,
    pub track_count: Option<i32>,
    pub cover: Option<String>,
}
