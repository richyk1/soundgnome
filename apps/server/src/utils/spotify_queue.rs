//! Runs the nightly downloads from Spotify at the times drawn for them.

use std::{panic::AssertUnwindSafe, sync::Arc, time::Duration};

use chrono::{NaiveDateTime, Utc};
use config::Config;
use diesel::SqliteConnection;
use domain::services::{
    download_service::QueuedOutcome, spotify_queue_service::MIN_GAP_MINUTES, ServiceLayer,
};
use futures::FutureExt;
use shared::{
    errors::Error,
    models::{TaskTrackError, TaskTrackValidation},
    types::SoundomeResult,
};
use tokio::sync::oneshot;

use crate::utils::task_executor::{TaskExecutor, Work};

const LOOK_EVERY: Duration = Duration::from_secs(20);

/// A time that passed longer ago, while the server was off or busy, is skipped:
/// catching up would bring the songs too close together.
fn missed_after() -> chrono::Duration {
    chrono::Duration::minutes(MIN_GAP_MINUTES)
}

pub fn start(services: Arc<ServiceLayer>, executor: Arc<TaskExecutor>) {
    std::thread::Builder::new()
        .name("soundome-spotify-queue".to_string())
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("failed to build spotify-queue tokio runtime");
            runtime.block_on(async {
                let mut looked = Utc::now().naive_utc();
                loop {
                    tokio::time::sleep(LOOK_EVERY).await;
                    let now = Utc::now().naive_utc();
                    match take_turn(&services, &executor, looked, now).await {
                        Ok(true) => looked = Utc::now().naive_utc() + missed_after(),
                        Ok(false) => looked = looked.max(now),
                        Err(e) => {
                            tracing::error!("Could not start a download from Spotify: {e}");
                            looked = looked.max(now);
                        }
                    }
                }
            });
        })
        .expect("failed to spawn spotify-queue thread");
}

/// Download a song if one is due, and wait for it. Returns whether it did.
async fn take_turn(
    services: &ServiceLayer,
    executor: &TaskExecutor,
    looked: NaiveDateTime,
    now: NaiveDateTime,
) -> SoundomeResult<bool> {
    let task_id = {
        let conn = &mut database::init_connection(&Config::get().database.url);
        let queue = &services.spotify_queue_service;
        let (night, plan) = queue.tonight(conn)?;
        let due = plan
            .iter()
            .any(|at| *at > looked && *at <= now && now - *at < missed_after());
        if !due
            || !downloader::spotify::is_available()
            || queue.is_resting(conn)?
            || queue.next(conn)?.is_none()
        {
            return Ok(false);
        }
        services.task_service.spotify_night(conn, &night)?.id
    };
    let Some(task_id) = task_id else {
        return Ok(false);
    };
    let (answer, done) = oneshot::channel();
    executor.enqueue(
        task_id,
        Work::SpotifySong {
            answer: Some(answer),
        },
    );
    // Dropped without an answer when the user cancels it, which is an end as well.
    let _ = done.await;
    Ok(true)
}

/// Download the next song and note in the history how it went. An error is no reason
/// to fail the night's task: the queue rests and goes on later.
pub async fn download_next(
    services: &ServiceLayer,
    conn: &mut SqliteConnection,
    task_id: i32,
) -> SoundomeResult<()> {
    let queue = &services.spotify_queue_service;
    let tasks = &services.task_service;
    // It may have waited behind another task, or a restart.
    if queue.is_resting(conn)? {
        return Ok(());
    }
    let mut stats = tasks.get_by_id(conn, task_id)?.stats.unwrap_or_default();
    while let Some(song) = queue.next(conn)? {
        stats.current = Some(song.title.clone());
        tasks.update_stats(conn, task_id, &stats)?;
        // Libraries can panic on an unexpected answer, which is an error like any other.
        let result = AssertUnwindSafe(services.download_service.download_queued(conn, &song))
            .catch_unwind()
            .await
            .unwrap_or_else(|_| Err(Error::Internal("it stopped unexpectedly".to_string())));
        match result {
            // Spotify wasn't asked for anything, so the turn goes to the next one.
            Ok(QueuedOutcome::NotNeeded) => {
                queue.remove(conn, &song)?;
                continue;
            }
            Ok(QueuedOutcome::Added(track)) => {
                queue.remove(conn, &song)?;
                queue.went_well(conn)?;
                stats.record(&track);
            }
            Ok(QueuedOutcome::Kept(reason)) => {
                queue.remove(conn, &song)?;
                queue.went_well(conn)?;
                stats.skipped += 1;
                stats.skipped_tracks.push(TaskTrackValidation {
                    track: song.title.clone(),
                    track_id: song.track_id,
                    reason: Some(reason.to_string()),
                });
            }
            Err(e) => {
                let until = queue.failed(conn, &song, &e)?;
                tracing::error!(
                    "Download from Spotify failed for {} ({}): {e}. Resting until {until} UTC",
                    song.title,
                    song.url
                );
                stats.fail(TaskTrackError {
                    track: song.title.clone(),
                    reason: e.to_string(),
                    track_id: song.track_id,
                    provider_url: Some(song.url.clone()),
                });
            }
        }
        break;
    }
    stats.current = None;
    tasks.update_stats(conn, task_id, &stats)
}
