use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use diesel::SqliteConnection;
use domain::ports::repositories::PlaylistQuery;
use domain::services::{playlist_service::PlaylistService, ServiceLayer};
use rocket::{delete, get, http::Status, post, serde::json::Json};
use rocket_okapi::openapi;
use schemars::JsonSchema;
use serde::Serialize;
use shared::{
    models::{AccountPlaylist, Platform, Playlist, SyncEntityType, Task},
    types::SoundomeResult,
};

use crate::utils::{
    account_playlists::AccountPlaylists,
    database::Db,
    error::CustomError,
    match_approval::CHANGING,
    response::{
        normalize_search, resolve_offset, resolve_page, resolve_page_size, PageDto, Success,
    },
};

// ================================================================================================
// DTOs
// ================================================================================================

#[derive(Debug, Serialize, JsonSchema)]
pub struct PlaylistDto {
    pub id: i32,
    pub name: String,
    pub source: String,
    pub owner: Option<String>,
    pub source_url: Option<String>,
    pub cover: Option<String>,
}

impl PlaylistDto {
    fn from_playlist(p: Playlist) -> Option<Self> {
        Some(Self {
            id: p.id?,
            name: p.name,
            source: p.source.as_ref().to_string(),
            owner: p.owner,
            source_url: p.source_url,
            cover: p.cover,
        })
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PlaylistTrackArtistDto {
    pub id: Option<i32>,
    pub name: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PlaylistTrackAlbumDto {
    pub id: Option<i32>,
    pub title: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PlaylistTrackDto {
    pub id: i32,
    pub title: String,
    pub artists: Vec<PlaylistTrackArtistDto>,
    pub album: Option<PlaylistTrackAlbumDto>,
    pub duration: Option<i32>,
    pub cover: Option<String>,
    pub genre: Option<String>,
    pub file_path: Option<String>,
    pub needs_validation: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PlaylistFiltersDto {
    pub sources: Vec<String>,
    pub owners: Vec<String>,
    pub has_unknown_owner: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ExportResult {
    pub path: String,
}

// ================================================================================================
// Routes
// ================================================================================================

/// List all playlists in the library.
#[openapi]
#[get("/playlists?<page>&<page_size>&<q>&<source>&<owner>")]
pub async fn get_all(
    page: Option<i64>,
    page_size: Option<i64>,
    q: Option<String>,
    source: Option<String>,
    owner: Option<String>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<PageDto<PlaylistDto>>, crate::utils::error::Error> {
    let services = Arc::clone(services);

    let page = resolve_page(page);
    let page_size = resolve_page_size(page_size);
    let query = PlaylistQuery {
        offset: resolve_offset(page, page_size),
        limit: page_size,
        search: normalize_search(&q),
        source: normalize_search(&source),
        owner: normalize_search(&owner),
    };

    db.run(move |conn| services.playlist_service.get_page(conn, query))
        .await
        .map(|result| {
            Json(PageDto {
                items: result
                    .items
                    .into_iter()
                    .filter_map(PlaylistDto::from_playlist)
                    .collect(),
                total: result.total,
                page,
                page_size,
            })
        })
        .map_err(|err: shared::errors::Error| {
            crate::utils::error::Error::Custom(CustomError {
                status: Status::InternalServerError,
                code: "Internal".to_string(),
                message: err.to_string(),
            })
        })
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PlaylistSyncDto {
    /// Subscription to delete to stop automatic syncing. `None` when it is off.
    pub schedule_id: Option<i32>,
    /// When the next automatic sync starts. `None` when automatic sync is off
    /// for this playlist or altogether.
    pub next_run: Option<String>,
    /// The latest sync, started by hand or automatically.
    pub last: Option<PlaylistSyncTaskDto>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PlaylistSyncTaskDto {
    pub task_id: i32,
    pub status: String,
    pub progress: i32,
    pub total: Option<i32>,
    pub added: i32,
    pub to_review: i32,
    /// In the library before this sync.
    pub already_had: i32,
    pub failed: usize,
    /// The first of the tracks that failed.
    pub failures: Vec<SyncFailureDto>,
    /// Why the whole sync stopped.
    pub error: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SyncFailureDto {
    pub track: String,
    pub reason: String,
}

const MAX_FAILURES_SHOWN: usize = 20;

impl PlaylistSyncTaskDto {
    fn from_task(task: Task) -> Option<Self> {
        let stats = task.stats.unwrap_or_default();
        Some(Self {
            task_id: task.id?,
            status: task.status.as_ref().to_string(),
            progress: task.progress,
            total: task.total,
            added: stats.downloaded,
            to_review: stats.to_validate,
            already_had: stats.skipped,
            failed: stats.errors.len(),
            failures: stats
                .errors
                .into_iter()
                .take(MAX_FAILURES_SHOWN)
                .map(|e| SyncFailureDto {
                    track: e.track,
                    reason: e.reason,
                })
                .collect(),
            error: task.error,
            updated_at: task.updated_at.map(|t| t.to_string()),
        })
    }
}

/// What is needed to say how the sync of any playlist stands.
struct SyncStates {
    schedules: HashMap<String, i32>,
    next_run: Option<String>,
    tasks: HashMap<String, Task>,
}

impl SyncStates {
    fn load(services: &ServiceLayer, conn: &mut SqliteConnection) -> SoundomeResult<Self> {
        let settings = services.sync_settings_service.get(conn)?;
        Ok(Self {
            schedules: services
                .sync_schedule_service
                .get_enabled(conn)?
                .into_iter()
                .filter(|s| s.entity_type == SyncEntityType::Playlist)
                .filter_map(|s| Some((fetcher::curate_source_url(&s.url), s.id?)))
                .collect(),
            next_run: settings
                .next_run
                .filter(|_| settings.enabled)
                .map(|t| t.to_string()),
            tasks: services.task_service.latest_playlist_syncs(conn)?,
        })
    }

    fn take(&mut self, url: &str) -> PlaylistSyncDto {
        let schedule_id = self.schedules.remove(url);
        PlaylistSyncDto {
            schedule_id,
            next_run: schedule_id.and(self.next_run.clone()),
            last: self
                .tasks
                .remove(url)
                .and_then(PlaylistSyncTaskDto::from_task),
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PlaylistLabelDto {
    pub id: i32,
    pub name: String,
    pub source: String,
    /// The liked songs of an account.
    pub liked: bool,
    pub track_ids: Vec<i32>,
}

/// Liked songs, and the playlists that sync automatically, with the tracks in them.
#[openapi]
#[get("/playlists/labels")]
pub async fn get_labels(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<PlaylistLabelDto>>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| {
        let synced: HashSet<String> = services
            .sync_schedule_service
            .get_enabled(conn)?
            .into_iter()
            .filter(|s| s.entity_type == SyncEntityType::Playlist)
            .map(|s| fetcher::curate_source_url(&s.url))
            .collect();
        let mut labels = Vec::new();
        for playlist in services.playlist_service.get_all(conn)? {
            let url = playlist.source_url.as_deref().unwrap_or_default();
            let liked = PlaylistService::is_liked(url);
            let Some(id) = playlist.id.filter(|_| liked || synced.contains(url)) else {
                continue;
            };
            labels.push(PlaylistLabelDto {
                id,
                name: playlist.name,
                source: playlist.source.as_ref().to_string(),
                liked,
                track_ids: services.playlist_service.get_track_ids(conn, id)?,
            });
        }
        labels.sort_by_key(|l| (!l.liked, l.id));
        Ok(Json(labels))
    })
    .await
    .map_err(internal)
}

/// Whether a playlist syncs automatically, and how its latest sync went.
#[openapi]
#[get("/playlists/<id>/sync")]
pub async fn get_sync(
    id: i32,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<PlaylistSyncDto>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| {
        let url = services
            .playlist_service
            .get_by_id(conn, id)?
            .source_url
            .unwrap_or_default();
        Ok(Json(SyncStates::load(&services, conn)?.take(&url)))
    })
    .await
    .map_err(internal)
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PlaylistChoiceDto {
    pub url: String,
    pub name: String,
    pub owner: Option<String>,
    /// Made by the connected account, as opposed to saved or added by link.
    pub own: bool,
    pub track_count: Option<i32>,
    pub cover: Option<String>,
    /// The playlist in the library, once it has been synced.
    pub library: Option<PlaylistDto>,
    pub sync: PlaylistSyncDto,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AccountState {
    Listed,
    /// Connected, but the platform did not answer.
    Failed,
    NotConnected,
    /// There is no account to connect, so playlists only come from links.
    LinksOnly,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PlaylistGroupDto {
    pub platform: String,
    pub account: AccountState,
    pub playlists: Vec<PlaylistChoiceDto>,
}

/// Every playlist of the connected accounts and of the library, by platform, with
/// how its sync stands. `refresh` asks the platforms again.
#[openapi]
#[get("/account-playlists?<refresh>")]
pub async fn get_account_playlists(
    refresh: Option<bool>,
    accounts: &rocket::State<AccountPlaylists>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<PlaylistGroupDto>>, crate::utils::error::Error> {
    let refresh = refresh.unwrap_or(false);
    let has_spotify = downloader::spotify::auth::is_connected();
    let has_soundcloud = fetcher::soundcloud::auth::stored_token().is_some();
    let has_youtube_music = fetcher::youtube_music::auth::is_connected();
    let (spotify, soundcloud, youtube_music) = rocket::tokio::join!(
        async {
            match has_spotify {
                true => Some(accounts.spotify(refresh).await),
                false => None,
            }
        },
        async {
            match has_soundcloud {
                true => Some(accounts.soundcloud(refresh).await),
                false => None,
            }
        },
        async {
            match has_youtube_music {
                true => Some(accounts.youtube_music(refresh).await),
                false => None,
            }
        }
    );
    let likes = |url: &str, name: &str| AccountPlaylist {
        url: url.to_string(),
        name: name.to_string(),
        owner: None,
        own: true,
        track_count: None,
        cover: None,
    };
    let listed = [
        (
            Platform::Spotify,
            spotify,
            likes(fetcher::spotify::Spotify::LIKED_URL, "Spotify Liked Songs"),
        ),
        (
            Platform::SoundCloud,
            soundcloud,
            likes(
                fetcher::soundcloud::Soundcloud::LIKES_URL,
                "SoundCloud Likes",
            ),
        ),
        (
            Platform::YoutubeMusic,
            youtube_music,
            likes(
                fetcher::youtube_music::YoutubeMusic::LIKED_URL,
                "Liked Music",
            ),
        ),
    ];

    let services = Arc::clone(services);
    db.run(move |conn| {
        let mut syncs = SyncStates::load(&services, conn)?;
        let mut library = services.playlist_service.get_all(conn)?;
        let mut groups = Vec::new();
        for (platform, playlists, likes) in listed {
            let account = match &playlists {
                None => AccountState::NotConnected,
                Some(None) => AccountState::Failed,
                Some(Some(_)) => AccountState::Listed,
            };
            let connected = playlists.is_some();
            let mut playlists = playlists.flatten().unwrap_or_default();
            // YouTube Music lists its likes among the playlists, with more details.
            let likes = match playlists.iter().position(|p| p.url == likes.url) {
                Some(i) => playlists.remove(i),
                None => likes,
            };
            let from_account = connected.then_some(likes).into_iter();
            let mut choices: Vec<PlaylistChoiceDto> = from_account
                .chain(playlists)
                .map(|p| {
                    let found = library
                        .iter()
                        .position(|l| l.source_url.as_deref() == Some(p.url.as_str()))
                        .map(|i| library.swap_remove(i));
                    PlaylistChoiceDto {
                        sync: syncs.take(&p.url),
                        url: p.url,
                        name: p.name,
                        owner: p.owner,
                        own: p.own,
                        track_count: p.track_count,
                        cover: p.cover,
                        library: found.and_then(PlaylistDto::from_playlist),
                    }
                })
                .collect();
            choices.extend(take_library(&mut library, &platform, &mut syncs));
            groups.push(PlaylistGroupDto {
                platform: platform.as_ref().to_string(),
                account,
                playlists: choices,
            });
        }
        // Platforms without an account, listed once something came from them.
        library.sort_by_key(|p| p.id);
        while let Some(platform) = library.first().map(|p| p.source.clone()) {
            groups.push(PlaylistGroupDto {
                platform: platform.as_ref().to_string(),
                account: AccountState::LinksOnly,
                playlists: take_library(&mut library, &platform, &mut syncs),
            });
        }
        Ok(Json(groups))
    })
    .await
    .map_err(internal)
}

/// Move a platform's playlists out of `library`, as added by link.
fn take_library(
    library: &mut Vec<Playlist>,
    platform: &Platform,
    syncs: &mut SyncStates,
) -> Vec<PlaylistChoiceDto> {
    let (mut taken, rest): (Vec<_>, Vec<_>) = std::mem::take(library)
        .into_iter()
        .partition(|p| p.source == *platform);
    *library = rest;
    taken.sort_by_key(|p| p.id);
    taken
        .into_iter()
        .map(|p| {
            let url = p.source_url.clone().unwrap_or_default();
            PlaylistChoiceDto {
                sync: syncs.take(&url),
                url,
                name: p.name.clone(),
                owner: p.owner.clone(),
                own: false,
                track_count: None,
                cover: p.cover.clone(),
                library: PlaylistDto::from_playlist(p),
            }
        })
        .collect()
}

fn internal(err: shared::errors::Error) -> crate::utils::error::Error {
    crate::utils::error::Error::Custom(CustomError {
        status: Status::InternalServerError,
        code: "Internal".to_string(),
        message: err.to_string(),
    })
}

/// Distinct sources and owners available for filtering playlists.
#[openapi]
#[get("/playlists/filters?<source>")]
pub async fn get_filters(
    source: Option<String>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<PlaylistFiltersDto>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    let source = normalize_search(&source);

    db.run(move |conn| {
        services
            .playlist_service
            .get_filter_options(conn, source.as_deref())
    })
    .await
    .map(|opts| {
        Json(PlaylistFiltersDto {
            sources: opts.sources,
            owners: opts.owners,
            has_unknown_owner: opts.has_unknown_owner,
        })
    })
    .map_err(|err: shared::errors::Error| {
        crate::utils::error::Error::Custom(CustomError {
            status: Status::InternalServerError,
            code: "Internal".to_string(),
            message: err.to_string(),
        })
    })
}

/// Get all tracks for a playlist.
#[openapi]
#[get("/playlists/<id>/tracks")]
pub async fn get_tracks(
    id: i32,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<PlaylistTrackDto>>, crate::utils::error::Error> {
    let services = Arc::clone(services);

    db.run(move |conn| services.playlist_service.get_tracks(conn, id))
        .await
        .map(|tracks| {
            Json(
                tracks
                    .into_iter()
                    .filter_map(|t| {
                        Some(PlaylistTrackDto {
                            id: t.id?,
                            title: t.title,
                            artists: t
                                .artists
                                .into_iter()
                                .map(|a| PlaylistTrackArtistDto {
                                    id: a.id,
                                    name: a.name,
                                })
                                .collect(),
                            album: t.album.map(|a| PlaylistTrackAlbumDto {
                                id: a.id,
                                title: a.title,
                            }),
                            duration: t.duration,
                            cover: t.cover,
                            genre: t.genre,
                            file_path: t.file_path.and_then(|p| p.to_str().map(|s| s.to_string())),
                            needs_validation: t.needs_validation,
                        })
                    })
                    .collect(),
            )
        })
        .map_err(|err: shared::errors::Error| match err {
            shared::errors::Error::NotFound(_) => crate::utils::error::Error::Custom(CustomError {
                status: Status::NotFound,
                code: "NotFound".to_string(),
                message: err.to_string(),
            }),
            _ => crate::utils::error::Error::Custom(CustomError {
                status: Status::InternalServerError,
                code: "Internal".to_string(),
                message: err.to_string(),
            }),
        })
}

/// Regenerate the M3U8 playlist file for a single playlist.
#[openapi]
#[post("/playlists/<id>/export")]
pub async fn export(
    id: i32,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Success>, crate::utils::error::Error> {
    let services = Arc::clone(services);

    db.run(move |conn| services.playlist_service.export_m3u8(conn, id))
        .await
        .map(|_| Json(Success { success: true }))
        .map_err(|err: shared::errors::Error| match err {
            shared::errors::Error::Database(_) => crate::utils::error::Error::Custom(CustomError {
                status: Status::NotFound,
                code: "NotFound".to_string(),
                message: err.to_string(),
            }),
            _ => crate::utils::error::Error::Custom(CustomError {
                status: Status::InternalServerError,
                code: "Internal".to_string(),
                message: err.to_string(),
            }),
        })
}

/// Delete a playlist (and its track associations).
///
/// Pass `?delete_tracks=true` to also delete every track in it with its audio file;
/// a sync doesn't download those again. Defaults to `false` (tracks are kept).
#[openapi]
#[delete("/playlists/<id>?<delete_tracks>")]
pub async fn delete(
    id: i32,
    delete_tracks: Option<bool>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Success>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    let delete_tracks = delete_tracks.unwrap_or(false);
    let _turn = CHANGING.lock().await;
    db.run(move |conn| {
        // First, so the playlist is still there to try again if a file can't be deleted.
        if delete_tracks {
            let tracks = services.playlist_service.get_tracks(conn, id)?;
            let ids: Vec<i32> = tracks.iter().filter_map(|t| t.id).collect();
            services.track_service.remove(conn, &ids)?;
        }
        services.playlist_service.delete_by_id(conn, id)
    })
    .await
    .map(|_| Json(Success { success: true }))
    .map_err(|err| {
        crate::utils::error::Error::Custom(CustomError {
            status: Status::InternalServerError,
            code: "Internal".to_string(),
            message: err.to_string(),
        })
    })
}
