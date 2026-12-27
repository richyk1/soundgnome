//! Serial (concurrency = 1) background task executor.
//!
//! The executor owns a single worker thread that pulls `QueuedJob`s from a FIFO
//! channel and runs them one at a time. Its purpose is to guarantee that
//! Soundome only ever runs **one** heavy job at a time, which:
//!
//! - avoids SQLite `database is locked` errors caused by two writers racing
//!   for the exclusive database lock on concurrent playlist syncs,
//! - keeps external API usage (Spotify, SoundCloud, YouTube, MusicBrainz…)
//!   well below rate-limit thresholds by not fanning out,
//! - prevents `yt-dlp` / `ffmpeg` from stepping on each other when the host
//!   has limited CPU or bandwidth.
//!
//! Producers (routes, scheduler) save a pending task and queue its work with
//! `enqueue`. Every job has a task, so everything that runs shows in Activity.
//!
//! Task lifecycle in DB:
//! - `Pending` — inserted by the caller, sitting in the queue.
//! - `Running` — set by the worker just before it starts the job.
//! - `Completed` / `Failed` / `Cancelled` — set by the worker when the job
//!   returns.

use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use config::Config;
use domain::services::{match_service::Certain, ServiceLayer};
use futures::FutureExt;
use shared::errors::Error;
use shared::models::{Task, TaskStats, TaskTrackValidation, TaskType, Track};
use shared::types::SoundomeResult;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::sync::{oneshot, Notify};

use crate::utils::{
    cancellation::CancellationRegistry,
    image_search::{self, ImageKind},
    match_approval, spotify_queue,
};

/// What a job does. Carries everything the worker needs, so it never touches
/// Rocket state.
pub enum Work {
    Playlist(String),
    Artist(String),
    Album(String),
    /// Download one track. A caller that waits for it gets it through `answer`.
    Track {
        url: String,
        answer: Option<oneshot::Sender<SoundomeResult<Track>>>,
    },
    IngestDir(PathBuf),
    ReferenceAudit,
    /// (Re)embed cover art into every library file in place.
    EmbedArtwork,
    /// Compute and store a fingerprint for every library file.
    Fingerprints,
    /// Add these matched tracks to the library. `from` is how certain the user wants
    /// them to be when they are approved unasked.
    ApproveMatches {
        track_ids: Vec<i32>,
        from: Option<f64>,
    },
    FindImages(ImageKind),
    /// Download the next song of the Spotify queue. `answer` hears when it is done.
    SpotifySong {
        answer: Option<oneshot::Sender<()>>,
    },
}

impl Work {
    /// The work of a saved task, to run it again. `None` for entries that only
    /// record something already done.
    pub fn of(task: &Task) -> Option<Self> {
        let payload: serde_json::Value = serde_json::from_str(&task.payload).ok()?;
        let text = |key: &str| payload.get(key)?.as_str().map(String::from);
        Some(match task.task_type {
            TaskType::SyncPlaylist => Self::Playlist(text("url")?),
            TaskType::SyncArtist => Self::Artist(text("url")?),
            TaskType::SyncAlbum => Self::Album(text("url")?),
            TaskType::DownloadTrack | TaskType::RestoreFile => Self::Track {
                url: text("url")?,
                answer: None,
            },
            TaskType::IngestDir => Self::IngestDir(text("ingest_dir")?.into()),
            TaskType::ReferenceAudit => Self::ReferenceAudit,
            TaskType::EmbedArtworkBackfill => Self::EmbedArtwork,
            TaskType::FingerprintBackfill => Self::Fingerprints,
            TaskType::ApproveMatches => Self::ApproveMatches {
                track_ids: serde_json::from_value(payload.get("track_ids")?.clone()).ok()?,
                from: payload.get("from").and_then(|v| v.as_f64()),
            },
            TaskType::FindImages => {
                Self::FindImages(serde_json::from_value(payload.get("images")?.clone()).ok()?)
            }
            TaskType::SpotifyNight => Self::SpotifySong { answer: None },
            TaskType::ReviewTracks | TaskType::LibraryChange => return None,
        })
    }

    /// The work of a task the user wants to run once more. The nightly downloads keep
    /// to their own times.
    pub fn again(task: &Task) -> Option<Self> {
        Self::of(task).filter(|work| !matches!(work, Self::SpotifySong { .. }))
    }
}

struct QueuedJob {
    task_id: i32,
    cancelled: Arc<AtomicBool>,
    work: Work,
}

/// Handle used by producers to enqueue jobs on the shared serial worker. Lives
/// inside `rocket::State<Arc<TaskExecutor>>`.
pub struct TaskExecutor {
    sender: UnboundedSender<QueuedJob>,
    registry: Arc<CancellationRegistry>,
    shutdown: Arc<Shutdown>,
}

/// Lets the server stop between two tracks instead of in the middle of one.
#[derive(Default)]
struct Shutdown {
    requested: AtomicBool,
    done: Notify,
}

/// How long a restart waits for the track being worked on.
const WIND_DOWN: Duration = Duration::from_secs(15);

impl TaskExecutor {
    /// Start the background worker thread and return a handle to enqueue jobs.
    ///
    /// The worker runs on its own dedicated OS thread with a current-thread
    /// Tokio runtime, so blocking downloads (yt-dlp) never stall the main
    /// Rocket runtime and the strict "one job at a time" invariant holds
    /// regardless of who enqueues.
    pub fn start(services: Arc<ServiceLayer>, registry: Arc<CancellationRegistry>) -> Self {
        let (sender, receiver) = tokio::sync::mpsc::unbounded_channel::<QueuedJob>();

        let shutdown = Arc::new(Shutdown::default());
        let worker_shutdown = shutdown.clone();
        let worker_registry = registry.clone();
        std::thread::Builder::new()
            .name("soundome-task-executor".to_string())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("failed to build task-executor tokio runtime");
                rt.block_on(worker_loop(
                    receiver,
                    services,
                    worker_registry,
                    worker_shutdown,
                ));
            })
            .expect("failed to spawn task-executor thread");

        Self {
            sender,
            registry,
            shutdown,
        }
    }

    /// Queue what the previous run left unfinished, so a restart costs nothing.
    pub fn resume(&self, services: &ServiceLayer, conn: &mut diesel::SqliteConnection) {
        let unfinished = match services.task_service.take_unfinished(conn) {
            Ok(tasks) => tasks,
            Err(e) => {
                tracing::error!("Could not read the unfinished tasks: {e}");
                return;
            }
        };
        for task in unfinished {
            let Some(id) = task.id else { continue };
            match Work::of(&task) {
                Some(work) => {
                    tracing::info!("Continuing task {id}");
                    self.enqueue(id, work);
                }
                None => {
                    let _ = services.task_service.set_failed(
                        conn,
                        id,
                        "Interrupted by a server restart",
                    );
                }
            }
        }
    }

    /// Finish the current track and stop. The task stays unfinished, so the next
    /// start continues it.
    pub async fn wind_down(&self) {
        let done = self.shutdown.done.notified();
        self.shutdown.requested.store(true, Ordering::Relaxed);
        self.registry.cancel_all();
        if tokio::time::timeout(WIND_DOWN, done).await.is_err() {
            tracing::info!("Stopping in the middle of a track, which will be done again");
        }
    }

    /// Queue the work of a pending task. Non-blocking; the task can be cancelled
    /// from here on.
    pub fn enqueue(&self, task_id: i32, work: Work) {
        let job = QueuedJob {
            task_id,
            cancelled: self.registry.register(task_id),
            work,
        };
        if let Err(err) = self.sender.send(job) {
            // The receiver only closes if the worker thread panicked, which
            // is fatal, so surface it clearly.
            tracing::error!("Task executor channel closed unexpectedly: {}", err);
        }
    }

    /// Queue a single-track download. The receiver resolves once the queue got to it
    /// and finished it, so no download ever bypasses the queue.
    pub fn enqueue_track(
        &self,
        task_id: i32,
        url: String,
    ) -> oneshot::Receiver<SoundomeResult<Track>> {
        let (answer, receiver) = oneshot::channel();
        self.enqueue(
            task_id,
            Work::Track {
                url,
                answer: Some(answer),
            },
        );
        receiver
    }
}

async fn worker_loop(
    mut receiver: UnboundedReceiver<QueuedJob>,
    services: Arc<ServiceLayer>,
    registry: Arc<CancellationRegistry>,
    shutdown: Arc<Shutdown>,
) {
    tracing::info!("Task executor started (serial, concurrency = 1)");

    while let Some(QueuedJob {
        task_id,
        cancelled,
        work,
    }) = receiver.recv().await
    {
        if shutdown.requested.load(Ordering::Relaxed) {
            break;
        }
        // Cancelled while it waited, which is already saved. It may have been queued
        // again since, so the task itself is left alone.
        if cancelled.load(Ordering::Relaxed) {
            registry.remove(task_id, &cancelled);
            continue;
        }
        let conn = &mut database::init_connection(&Config::get().database.url);
        if let Err(e) = services.task_service.set_running(conn, task_id) {
            tracing::error!("Failed to set task {} as running: {}", task_id, e);
        }
        // Libraries for the platforms can panic on an unexpected answer. That ends
        // this job, not the queue with everything waiting in it.
        let result = AssertUnwindSafe(run(&services, conn, task_id, &cancelled, work))
            .catch_unwind()
            .await
            .unwrap_or_else(|_| Err(Error::Internal("the task stopped unexpectedly".to_string())));
        if shutdown.requested.load(Ordering::Relaxed) && matches!(result, Err(Error::Cancelled)) {
            break;
        }
        finalize_task(&services, conn, task_id, result);
        registry.remove(task_id, &cancelled);
    }

    // Kept for a shutdown that asks after this point, too.
    shutdown.done.notify_one();
}

async fn run(
    services: &ServiceLayer,
    conn: &mut diesel::SqliteConnection,
    task_id: i32,
    cancelled: &Arc<AtomicBool>,
    work: Work,
) -> SoundomeResult<()> {
    let downloads = &services.download_service;
    let flag = Some(cancelled.clone());
    match work {
        Work::Playlist(url) => downloads
            .sync_playlist_from_url(&url, conn, Some(task_id), flag)
            .await
            .map(|_| ()),
        Work::Artist(url) => downloads
            .sync_artist_from_url(&url, conn, Some(task_id), flag)
            .await
            .map(|_| ()),
        Work::Album(url) => downloads
            .sync_album_from_url(&url, conn, Some(task_id), flag)
            .await
            .map(|_| ()),
        Work::Track { url, answer } => {
            let result = downloads.download_track_from_url(&url, conn).await;
            let outcome = save_track_outcome(services, conn, task_id, &result);
            if let Some(answer) = answer {
                // The caller may have given up by now.
                let _ = answer.send(result);
            }
            outcome
        }
        Work::IngestDir(dir) => ingest(services, conn, task_id, cancelled, &dir).await,
        Work::ReferenceAudit => {
            services
                .data_quality_service
                .run_remote_reference_audit(conn, task_id, cancelled)
                .await
        }
        Work::EmbedArtwork => downloads
            .backfill_artwork(conn, Some(task_id), cancelled)
            .await
            .map(|_| ()),
        Work::Fingerprints => downloads
            .backfill_fingerprints(conn, Some(task_id), cancelled)
            .await
            .map(|_| ()),
        Work::ApproveMatches { track_ids, from } => {
            let certain = from.map_or(Certain::Sure, Certain::From);
            match_approval::approve(services, conn, task_id, &track_ids, certain, cancelled).await
        }
        Work::SpotifySong { answer } => {
            let result = spotify_queue::download_next(services, conn, task_id).await;
            if let Some(answer) = answer {
                let _ = answer.send(());
            }
            result
        }
        Work::FindImages(kind) => image_search::run(services, conn, task_id, kind, cancelled).await,
    }
}

/// Tell the history which track a single download was about and what became of it.
fn save_track_outcome(
    services: &ServiceLayer,
    conn: &mut diesel::SqliteConnection,
    task_id: i32,
    result: &SoundomeResult<Track>,
) -> SoundomeResult<()> {
    let mut stats = TaskStats::default();
    match result {
        Ok(track) => {
            stats.record(track);
            services
                .task_service
                .update_label(conn, task_id, &track.title)?;
        }
        Err(Error::TrackExists(name)) => {
            stats.skipped = 1;
            stats.skipped_tracks.push(TaskTrackValidation {
                track: name.clone(),
                track_id: None,
                reason: Some("Already in library".to_string()),
            });
            services.task_service.update_label(conn, task_id, name)?;
        }
        Err(e) => return Err(Error::Custom(e.to_string())),
    }
    services.task_service.update_stats(conn, task_id, &stats)
}

async fn ingest(
    services: &ServiceLayer,
    conn: &mut diesel::SqliteConnection,
    task_id: i32,
    cancelled: &AtomicBool,
    dir: &Path,
) -> SoundomeResult<()> {
    let errors = services
        .download_service
        .ingest_local_dir(conn, dir, task_id, cancelled)
        .await?;
    if errors > 0 {
        tracing::warn!(
            "Ingest of {:?} finished with errors; keeping the upload session so the failed files can be retried",
            dir
        );
    } else if dir.components().any(|c| c.as_os_str() == "_uploads")
        && dir.file_name().is_some_and(|n| n != "_uploads")
    {
        if let Err(e) = std::fs::remove_dir_all(dir) {
            tracing::warn!("Failed to clean upload session dir {:?}: {}", dir, e);
        }
    }
    Ok(())
}

fn finalize_task(
    services: &Arc<ServiceLayer>,
    conn: &mut diesel::SqliteConnection,
    task_id: i32,
    result: SoundomeResult<()>,
) {
    match result {
        Ok(()) => {
            if let Err(e) = services.task_service.set_completed(conn, task_id) {
                tracing::error!("Failed to mark task {} as completed: {}", task_id, e);
            }
        }
        Err(Error::Cancelled) => {
            tracing::info!("Task {} was cancelled", task_id);
            if let Err(e) = services.task_service.set_cancelled(conn, task_id) {
                tracing::error!("Failed to mark task {} as cancelled: {}", task_id, e);
            }
        }
        Err(e) => {
            tracing::error!("Task {} failed: {}", task_id, e);
            if let Err(e2) = services
                .task_service
                .set_failed(conn, task_id, &e.to_string())
            {
                tracing::error!("Failed to mark task {} as failed: {}", task_id, e2);
            }
        }
    }
}
