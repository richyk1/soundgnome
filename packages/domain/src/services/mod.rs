use std::sync::Arc;

mod resources;
pub use resources::*;

use crate::ports::repositories;

pub mod download_service;
pub mod scan_service;
pub mod sound;

// =================================================================================
// Service Layer
// =================================================================================

pub struct ServiceLayer {
    pub track_service: Arc<track_service::TrackService>,
    pub album_service: Arc<album_service::AlbumService>,
    pub artist_service: Arc<artist_service::ArtistService>,
    pub playlist_service: Arc<playlist_service::PlaylistService>,
    pub sync_schedule_service: Arc<sync_schedule_service::SyncScheduleService>,
    pub sync_settings_service: Arc<sync_settings_service::SyncSettingsService>,
    pub task_service: Arc<task_service::TaskService>,
    pub data_quality_service: Arc<data_quality_service::DataQualityService>,
    pub match_service: Arc<match_service::MatchService>,
    pub copies_service: Arc<copies_service::CopiesService>,
    pub spotify_queue_service: Arc<spotify_queue_service::SpotifyQueueService>,
    pub free_version_service: Arc<free_version_service::FreeVersionService>,
    pub on_spotify_service: Arc<on_spotify_service::OnSpotifyService>,

    pub download_service: Arc<download_service::DownloadService>,
    pub scan_service: Arc<scan_service::ScanService>,
}

impl ServiceLayer {
    pub fn new(repositories: Arc<repositories::RepositoryLayer>) -> Self {
        // Resource services
        let track_service = Arc::new(track_service::TrackService::new(
            repositories.track.clone(),
            repositories.album.clone(),
            repositories.artist.clone(),
        ));
        let album_service = Arc::new(album_service::AlbumService::new(
            repositories.album.clone(),
            repositories.artist.clone(),
        ));
        let artist_service = Arc::new(artist_service::ArtistService::new(
            repositories.artist.clone(),
        ));
        let playlist_service = Arc::new(playlist_service::PlaylistService::new(
            repositories.playlist.clone(),
            repositories.track.clone(),
        ));
        let sync_schedule_service = Arc::new(sync_schedule_service::SyncScheduleService::new(
            repositories.sync_schedule.clone(),
        ));
        let sync_settings_service = Arc::new(sync_settings_service::SyncSettingsService::new(
            repositories.sync_settings.clone(),
        ));
        let task_service = Arc::new(task_service::TaskService::new(repositories.task.clone()));
        let data_quality_service = Arc::new(data_quality_service::DataQualityService::new(
            repositories.data_quality.clone(),
            repositories.artist.clone(),
            repositories.album.clone(),
            repositories.track.clone(),
            repositories.playlist.clone(),
            task_service.clone(),
        ));

        let copies_service = Arc::new(copies_service::CopiesService::new(
            repositories.track.clone(),
            data_quality_service.clone(),
        ));
        let match_service = Arc::new(match_service::MatchService::new(
            repositories.match_cache.clone(),
            repositories.track.clone(),
            copies_service.clone(),
        ));

        let spotify_queue_service = Arc::new(spotify_queue_service::SpotifyQueueService::new(
            repositories.spotify_queue.clone(),
        ));

        let free_version_service = Arc::new(free_version_service::FreeVersionService::new(
            repositories.free_version.clone(),
            repositories.track.clone(),
        ));

        let on_spotify_service = Arc::new(on_spotify_service::OnSpotifyService::new(
            repositories.on_spotify.clone(),
            repositories.track.clone(),
            repositories.spotify_queue.clone(),
        ));

        // Services
        let download_service = Arc::new(download_service::DownloadService::new(
            track_service.clone(),
            album_service.clone(),
            artist_service.clone(),
            playlist_service.clone(),
            task_service.clone(),
            data_quality_service.clone(),
            spotify_queue_service.clone(),
        ));

        let scan_service = Arc::new(scan_service::ScanService::new(repositories.track.clone()));

        Self {
            track_service,
            album_service,
            artist_service,
            playlist_service,
            sync_schedule_service,
            sync_settings_service,
            task_service,
            data_quality_service,
            match_service,
            copies_service,
            spotify_queue_service,
            free_version_service,
            on_spotify_service,

            download_service,
            scan_service,
        }
    }
}
