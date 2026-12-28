//! Looks for the artist's own free download of SoundCloud tracks, one after another, and
//! uses those that are certainly better.

use std::{sync::Arc, time::Duration};

use config::Config;
use diesel::SqliteConnection;
use domain::services::{
    download_service::FreeVersionCheck,
    free_version_service::{FreeVersionService, Offer},
    ServiceLayer,
};
use downloader::hypeddit::{self, Found};
use fetcher::soundcloud::Soundcloud;
use rand::Rng;
use shared::{
    models::{TaskTrackValidation, Track},
    types::SoundomeResult,
};

use crate::utils::{match_approval::CHANGING, match_lookup::tasks_active};

/// How often to look for tracks that are new.
const IDLE: Duration = Duration::from_secs(10 * 60);
const BUSY: Duration = Duration::from_secs(30);
/// After this many errors in a row the site is left alone for a while.
const MAX_FAILURES: u32 = 3;
const REST: Duration = Duration::from_secs(6 * 60 * 60);

pub fn start(services: Arc<ServiceLayer>) {
    if !Config::get().downloader.free_versions {
        return;
    }
    std::thread::Builder::new()
        .name("soundome-free-versions".to_string())
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("failed to build free-versions tokio runtime");
            runtime.block_on(async {
                let conn = &mut database::init_connection(&Config::get().database.url);
                loop {
                    let pause = match look(&services, conn).await {
                        Ok(pause) => pause,
                        Err(e) => {
                            tracing::warn!("Could not look for free downloads: {e}");
                            IDLE
                        }
                    };
                    tokio::time::sleep(pause).await;
                }
            });
        })
        .expect("failed to spawn free-versions thread");
}

/// Give a track the better file that was found for it.
pub async fn accept(
    services: &ServiceLayer,
    conn: &mut SqliteConnection,
    offer: &Offer,
) -> SoundomeResult<Track> {
    let track = services
        .download_service
        .use_free_version(conn, offer)
        .await?;
    if let Some(id) = track.id {
        services
            .free_version_service
            .note(conn, id, "accepted", Some(&offer.url))?;
    }
    Ok(track)
}

/// Use every version that leaves nothing to choose. The others are asked about in Data
/// quality, and so is one that can't be put in place.
async fn use_certain(services: &ServiceLayer, conn: &mut SqliteConnection) -> SoundomeResult<()> {
    let versions = &services.free_version_service;
    let certain = versions.offers(conn)?.into_iter().filter(Offer::is_certain);
    let ids: Vec<i32> = certain.filter_map(|offer| offer.track.id).collect();
    let mut improved = Vec::new();
    for id in ids {
        let _turn = CHANGING.lock().await;
        // Answered in the meantime, perhaps.
        let Some(offer) = versions.get(conn, id)? else {
            continue;
        };
        match accept(services, conn, &offer).await {
            Ok(track) => improved.push(TaskTrackValidation {
                track: track.display(),
                track_id: track.id,
                reason: None,
            }),
            Err(e) => tracing::warn!("Could not use the better version of track {id}: {e}"),
        }
    }
    if !improved.is_empty() {
        let label = match improved.as_slice() {
            [one] => format!("Better file for {}", one.track),
            all => format!("Better files for {} tracks", all.len()),
        };
        services.task_service.record_change(conn, label, improved);
    }
    Ok(())
}

/// Go through the next tracks. Returns how long to wait before the ones after them.
async fn look(services: &ServiceLayer, conn: &mut SqliteConnection) -> SoundomeResult<Duration> {
    if tasks_active(conn, services)? {
        return Ok(BUSY);
    }
    let versions = &services.free_version_service;
    versions.sweep(conn)?;
    use_certain(services, conn).await?;
    let tracks = versions.unchecked(conn, Soundcloud::IDS_AT_ONCE)?;
    if tracks.is_empty() {
        return Ok(IDLE);
    }
    let ids: Vec<String> = tracks.iter().map(|(_, id)| id.clone()).collect();
    let mut links = Soundcloud::new().await?.free_download_links(&ids).await?;

    let mut failures = 0;
    for (track_id, soundcloud_id) in tracks {
        let Some(url) = links.remove(&soundcloud_id) else {
            versions.note(conn, track_id, "no_link", None)?;
            continue;
        };
        while tasks_active(conn, services)? {
            tokio::time::sleep(BUSY).await;
        }
        let outcome = match check(services, conn, track_id, &url).await {
            Ok(outcome) => {
                failures = 0;
                outcome
            }
            Err(e) => {
                tracing::warn!("Free download of track {track_id} ({url}) failed: {e}");
                failures += 1;
                Some("failed")
            }
        };
        match outcome {
            Some(outcome) => versions.note(conn, track_id, outcome, Some(&url))?,
            None => use_certain(services, conn).await?,
        }
        if failures >= MAX_FAILURES {
            return Ok(REST);
        }
        let pause = rand::thread_rng().gen_range(20..60);
        tokio::time::sleep(Duration::from_secs(pause)).await;
    }
    Ok(Duration::from_secs(1))
}

/// Fetch one and compare it. Returns the outcome, or nothing when it is offered.
async fn check(
    services: &ServiceLayer,
    conn: &mut SqliteConnection,
    track_id: i32,
    url: &str,
) -> SoundomeResult<Option<&'static str>> {
    let dir = FreeVersionService::dir();
    let file = match hypeddit::download(url, &dir, &track_id.to_string()).await? {
        Found::File(file) => file,
        Found::NotAvailable(why) => {
            tracing::info!("No free download for track {track_id}: {url} {why}");
            return Ok(Some("unavailable"));
        }
    };
    let judged = services
        .download_service
        .check_free_version(conn, track_id, url, &file);
    let same_recording = match judged {
        Ok(FreeVersionCheck::SameRecording) => true,
        Ok(FreeVersionCheck::OtherVersion) => false,
        Ok(FreeVersionCheck::NotBetter(why)) => {
            tracing::info!("Leaving the free download of track {track_id}: {why}");
            std::fs::remove_file(&file)?;
            return Ok(Some("not_better"));
        }
        Err(e) => {
            std::fs::remove_file(&file)?;
            return Err(e);
        }
    };
    tracing::info!("Found a better version of track {track_id}: {url}");
    services
        .free_version_service
        .offer(conn, track_id, url, &file, same_recording)?;
    Ok(None)
}
