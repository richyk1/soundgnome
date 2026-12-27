use std::sync::Arc;

use domain::services::ServiceLayer;
use rocket::{get, http::Status, post, serde::json::Json};
use rocket_okapi::openapi;
use schemars::JsonSchema;
use serde::Serialize;
use shared::models::{Task, TaskStatus, TaskTrackValidation};

use crate::utils::{
    cancellation::CancellationRegistry,
    database::Db,
    error::CustomError,
    task_executor::{TaskExecutor, Work},
};

// ================================================================================================
// DTOs
// ================================================================================================

#[derive(Debug, Serialize, JsonSchema)]
pub struct TaskTrackErrorDto {
    pub track: String,
    pub reason: String,
    pub provider_url: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TaskTrackDto {
    pub track: String,
    pub track_id: Option<i32>,
    pub reason: Option<String>,
}

fn tracks(list: Vec<TaskTrackValidation>, most: usize) -> Vec<TaskTrackDto> {
    let older = list.len().saturating_sub(most);
    list.into_iter()
        .skip(older)
        .map(|t| TaskTrackDto {
            track: t.track,
            track_id: t.track_id,
            reason: t.reason,
        })
        .collect()
}

/// A list of tasks only carries the latest tracks of each. One task has them all.
const LATEST: usize = 3;

#[derive(Debug, Serialize, JsonSchema)]
pub struct TaskStatsDto {
    /// Tracks fully downloaded and moved to library.
    pub downloaded: i32,
    /// Tracks saved as "needs_validation" (staged, awaiting approval).
    pub to_validate: i32,
    /// Tracks already in library — linked but not re-downloaded.
    pub skipped: i32,
    /// Songs left for the nightly downloads from Spotify.
    pub waiting: i32,
    /// Tracks that aren't in the playlist anymore, but stay in the library.
    pub unlinked: i32,
    /// Per-track failures that did not abort the whole sync.
    pub errors: Vec<TaskTrackErrorDto>,
    /// What is being worked on right now.
    pub current: Option<String>,
    pub removed: usize,
    pub added_tracks: Vec<TaskTrackDto>,
    pub to_validate_tracks: Vec<TaskTrackDto>,
    pub skipped_tracks: Vec<TaskTrackDto>,
    pub removed_tracks: Vec<TaskTrackDto>,
    /// Live progress of an in-flight AI metadata curation phase, if one is running.
    pub ai_curation: Option<AiCurationProgressDto>,
    /// Live progress of an in-flight maintenance backfill (fingerprint / artwork).
    pub backfill: Option<BackfillProgressDto>,
}

/// Live progress of an AI metadata curation batch loop (title/artist cleanup).
#[derive(Debug, Serialize, JsonSchema)]
pub struct AiCurationProgressDto {
    /// Number of tracks processed so far across completed batches.
    pub processed: i32,
    /// Total number of tracks to curate in this phase.
    pub total: i32,
}

/// Live progress of a one-shot library maintenance backfill.
#[derive(Debug, Serialize, JsonSchema)]
pub struct BackfillProgressDto {
    /// `"fingerprint"` or `"artwork"`.
    pub kind: String,
    /// Items successfully processed.
    pub ok: i32,
    /// Items intentionally skipped (already done / no source / no file).
    pub skipped: i32,
    /// Items that errored without aborting the run.
    pub errors: i32,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TaskDto {
    pub id: i32,
    pub task_type: String,
    pub status: String,
    pub label: Option<String>,
    pub progress: i32,
    pub total: Option<i32>,
    pub error: Option<String>,
    pub stats: Option<TaskStatsDto>,
    /// Platform/source inferred from payload URL (e.g. "soundcloud", "spotify")
    pub source_platform: Option<String>,
    /// Whether it can be run again.
    pub can_retry: bool,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

impl TaskDto {
    fn extract_platform_from_url(url: &str) -> Option<String> {
        if url.contains("soundcloud.com") {
            Some("soundcloud".to_string())
        } else if url.contains("spotify.com") {
            Some("spotify".to_string())
        } else if url.contains("music.youtube.com") {
            // Must be checked before the plain "youtube.com" branch below, since
            // "music.youtube.com" also contains "youtube.com" as a substring.
            Some("youtube_music".to_string())
        } else if url.contains("youtube.com") || url.contains("youtu.be") {
            Some("youtube".to_string())
        } else {
            None
        }
    }

    fn from_task(task: Task) -> Option<Self> {
        Self::with_tracks(task, LATEST)
    }

    fn with_tracks(task: Task, most: usize) -> Option<Self> {
        // Extract URL from payload to determine source platform
        let source_platform = serde_json::from_str::<serde_json::Value>(&task.payload)
            .ok()
            .and_then(|v| v.get("url").and_then(|u| u.as_str()).map(|s| s.to_string()))
            .and_then(|url| Self::extract_platform_from_url(&url));

        let can_retry = Work::again(&task).is_some();
        let stats = task.stats.map(|s| TaskStatsDto {
            downloaded: s.downloaded,
            to_validate: s.to_validate,
            skipped: s.skipped,
            waiting: s.waiting,
            unlinked: s.unlinked,
            errors: s
                .errors
                .into_iter()
                .map(|e| TaskTrackErrorDto {
                    track: e.track,
                    reason: e.reason,
                    provider_url: e.provider_url,
                })
                .collect(),
            current: s.current,
            removed: s.removed_tracks.len(),
            added_tracks: tracks(s.added_tracks, most),
            to_validate_tracks: tracks(s.to_validate_tracks, most),
            skipped_tracks: tracks(s.skipped_tracks, most),
            removed_tracks: tracks(s.removed_tracks, most),
            ai_curation: s.ai_curation.map(|a| AiCurationProgressDto {
                processed: a.processed,
                total: a.total,
            }),
            backfill: s.backfill.map(|b| BackfillProgressDto {
                kind: b.kind,
                ok: b.ok,
                skipped: b.skipped,
                errors: b.errors,
            }),
        });
        Some(Self {
            id: task.id?,
            task_type: task.task_type.as_ref().to_string(),
            status: task.status.as_ref().to_string(),
            label: task.label,
            progress: task.progress,
            total: task.total,
            error: task.error,
            stats,
            source_platform,
            can_retry,
            created_at: task.created_at.map(|t| t.to_string()),
            updated_at: task.updated_at.map(|t| t.to_string()),
        })
    }
}

// ================================================================================================
// Routes
// ================================================================================================

/// List all tasks (most recent first).
#[openapi]
#[get("/tasks")]
pub async fn get_all(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<TaskDto>>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| services.task_service.get_all(conn))
        .await
        .map(|tasks| Json(tasks.into_iter().filter_map(TaskDto::from_task).collect()))
        .map_err(|err| {
            crate::utils::error::Error::Custom(CustomError {
                status: Status::InternalServerError,
                code: "Internal".to_string(),
                message: err.to_string(),
            })
        })
}

/// Cheap `{ count }` used by the header badge poll, instead of fetching every
/// task just to filter by status client-side.
#[openapi]
#[get("/tasks/active-count")]
pub async fn get_active_count(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<crate::utils::response::CountDto>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| {
        let pending = services.task_service.count_by_status(conn, "Pending")?;
        let running = services.task_service.count_by_status(conn, "Running")?;
        Ok::<i64, shared::errors::Error>(pending + running)
    })
    .await
    .map(|count| Json(crate::utils::response::CountDto { count }))
    .map_err(|err| {
        crate::utils::error::Error::Custom(CustomError {
            status: Status::InternalServerError,
            code: "Internal".to_string(),
            message: err.to_string(),
        })
    })
}

/// Get a single task by ID (use for polling).
#[openapi]
#[get("/tasks/<id>")]
pub async fn get_by_id(
    id: i32,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<TaskDto>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| services.task_service.get_by_id(conn, id))
        .await
        .and_then(|task| {
            TaskDto::with_tracks(task, usize::MAX)
                .ok_or_else(|| shared::errors::Error::NotFound("Task has no id".to_string()))
        })
        .map(Json)
        .map_err(|err| {
            crate::utils::error::Error::Custom(CustomError {
                status: Status::NotFound,
                code: "NotFound".to_string(),
                message: err.to_string(),
            })
        })
}

/// Retry a failed, interrupted, or completed(-with-errors) task. Resets progress
/// to 0 and re-enqueues the background job. Already-downloaded tracks are skipped
/// by dedup, so a retry effectively re-attempts only the previously errored ones.
#[openapi]
#[post("/tasks/<id>/retry")]
pub async fn retry(
    id: i32,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
    executor: &rocket::State<Arc<TaskExecutor>>,
) -> Result<Json<TaskDto>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    let (task, work) = db
        .run(move |conn| {
            let task = services.task_service.get_by_id(conn, id)?;
            // Queued twice, it would run twice.
            if matches!(task.status, TaskStatus::Pending | TaskStatus::Running) {
                return Err(shared::errors::Error::Custom(format!(
                    "Task {id} is already running"
                )));
            }
            let work = Work::again(&task).ok_or_else(|| {
                shared::errors::Error::Custom(format!("Task {id} cannot be run again"))
            })?;
            Ok((services.task_service.reset_for_retry(conn, id)?, work))
        })
        .await
        .map_err(|err| {
            crate::utils::error::Error::Custom(CustomError {
                status: Status::BadRequest,
                code: "RetryFailed".to_string(),
                message: err.to_string(),
            })
        })?;
    executor.enqueue(id, work);

    TaskDto::from_task(task)
        .ok_or_else(|| {
            crate::utils::error::Error::Custom(CustomError {
                status: Status::InternalServerError,
                code: "Internal".to_string(),
                message: "Task has no id".to_string(),
            })
        })
        .map(Json)
}

/// Cancel a running task gracefully. The task will stop at the next track boundary.
#[openapi]
#[post("/tasks/<id>/cancel")]
pub async fn cancel(
    id: i32,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
    registry: &rocket::State<Arc<CancellationRegistry>>,
) -> Result<Json<TaskDto>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    let registry = Arc::clone(registry);

    // Verify the task exists and is running
    let services_for_get = services.clone();
    let task = db
        .run(move |conn| services_for_get.task_service.get_by_id(conn, id))
        .await
        .map_err(|err| {
            crate::utils::error::Error::Custom(CustomError {
                status: Status::NotFound,
                code: "NotFound".to_string(),
                message: err.to_string(),
            })
        })?;

    if task.status != TaskStatus::Running && task.status != TaskStatus::Pending {
        return Err(crate::utils::error::Error::Custom(CustomError {
            status: Status::BadRequest,
            code: "InvalidState".to_string(),
            message: format!(
                "Task {} is in status {:?} and cannot be cancelled",
                id, task.status
            ),
        }));
    }

    // One that still waits is over at once: the queue skips it.
    let signalled = registry.cancel(id);
    let over = !signalled || task.status == TaskStatus::Pending;
    if over {
        db.run(move |conn| services.task_service.set_cancelled(conn, id))
            .await
            .map_err(|err| {
                crate::utils::error::Error::Custom(CustomError {
                    status: Status::InternalServerError,
                    code: "Internal".to_string(),
                    message: err.to_string(),
                })
            })?;
    }

    // Return updated task state (may still show Running until the worker picks up the signal)
    let mut dto = TaskDto::from_task(task).ok_or_else(|| {
        crate::utils::error::Error::Custom(CustomError {
            status: Status::InternalServerError,
            code: "Internal".to_string(),
            message: "Task has no id".to_string(),
        })
    })?;
    dto.status = if over { "Cancelled" } else { "Cancelling" }.to_string();

    Ok(Json(dto))
}
