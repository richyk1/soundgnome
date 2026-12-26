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
