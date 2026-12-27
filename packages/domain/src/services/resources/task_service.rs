use std::{collections::HashMap, sync::Arc};

use diesel::SqliteConnection;

use crate::ports::repositories::TaskRepository;
use shared::models::{Task, TaskStats, TaskStatus, TaskTrackValidation, TaskType, Track};

/// Tracks reviewed no further apart than this count as one sitting.
const REVIEW_SITTING: chrono::Duration = chrono::Duration::minutes(30);

/// Restarts a running task may see in a row without any progress.
const MAX_RESTARTS: i32 = 5;

fn new_task(
    task_type: TaskType,
    status: TaskStatus,
    payload: serde_json::Value,
    label: Option<String>,
) -> Task {
    Task {
        id: None,
        task_type,
        status,
        payload: payload.to_string(),
        label,
        progress: 0,
        total: None,
        error: None,
        stats: None,
        created_at: None,
        updated_at: None,
    }
}

pub struct TaskService {
    task_repo: Arc<dyn TaskRepository + Send + Sync>,
}

impl TaskService {
    pub fn new(task_repo: Arc<dyn TaskRepository + Send + Sync>) -> Self {
        Self { task_repo }
    }

    pub fn get_by_id(
        &self,
        conn: &mut SqliteConnection,
        id: i32,
    ) -> shared::types::SoundomeResult<Task> {
        self.task_repo.get_by_id(conn, id)
    }

    pub fn get_all(&self, conn: &mut SqliteConnection) -> shared::types::SoundomeResult<Vec<Task>> {
        self.task_repo.get_all(conn)
    }

    /// Tasks of a type that are waiting or running.
    pub fn get_active(
        &self,
        conn: &mut SqliteConnection,
        task_type: TaskType,
    ) -> shared::types::SoundomeResult<Vec<Task>> {
        let mut tasks = self.task_repo.get_all(conn)?;
        tasks.retain(|t| {
            t.task_type == task_type
                && matches!(t.status, TaskStatus::Pending | TaskStatus::Running)
        });
        Ok(tasks)
    }

    /// The latest sync of every playlist by its link, whatever became of it.
    pub fn latest_playlist_syncs(
        &self,
        conn: &mut SqliteConnection,
    ) -> shared::types::SoundomeResult<HashMap<String, Task>> {
        let mut tasks = self.task_repo.get_all(conn)?;
        tasks.retain(|t| t.task_type == TaskType::SyncPlaylist);
        // Not by update time: a restart also touches old tasks it finds unfinished.
        // One that is running again is current, however old.
        tasks.sort_by_key(|t| {
            let active = matches!(t.status, TaskStatus::Pending | TaskStatus::Running);
            (active, t.id)
        });
        Ok(tasks
            .into_iter()
            .filter_map(|task| {
                let payload: serde_json::Value = serde_json::from_str(&task.payload).ok()?;
                let url = fetcher::curate_source_url(payload.get("url")?.as_str()?);
                Some((url, task))
            })
            .collect())
    }

    /// Create a new pending task.
    pub fn create(
        &self,
        conn: &mut SqliteConnection,
        task_type: TaskType,
        payload: serde_json::Value,
        label: Option<String>,
    ) -> shared::types::SoundomeResult<Task> {
        self.task_repo.create(
            conn,
            &new_task(task_type, TaskStatus::Pending, payload, label),
        )
    }

    /// The entry for everything downloaded from Spotify in this night.
    pub fn spotify_night(
        &self,
        conn: &mut SqliteConnection,
        night: &str,
    ) -> shared::types::SoundomeResult<Task> {
        let payload = serde_json::json!({ "night": night });
        let saved = payload.to_string();
        match self
            .task_repo
            .get_all(conn)?
            .into_iter()
            .find(|t| t.task_type == TaskType::SpotifyNight && t.payload == saved)
        {
            Some(task) => Ok(task),
            None => self.create(conn, TaskType::SpotifyNight, payload, None),
        }
    }

    /// Put a change that is already done in the history. Failing to do so does not
    /// undo the change, so it is only logged.
    pub fn record_change(
        &self,
        conn: &mut SqliteConnection,
        label: String,
        removed: Vec<TaskTrackValidation>,
    ) {
        let task = new_task(
            TaskType::LibraryChange,
            TaskStatus::Completed,
            serde_json::json!({}),
            Some(label),
        );
        let saved = self.task_repo.create(conn, &task).and_then(|task| {
            let stats = TaskStats {
                removed_tracks: removed,
                ..Default::default()
            };
            match task.id {
                Some(id) if !stats.removed_tracks.is_empty() => {
                    self.task_repo.update_stats(conn, id, &stats)
                }
                _ => Ok(()),
            }
        });
        if let Err(e) = saved {
            tracing::warn!("Could not add a change to the history: {e}");
        }
    }

    /// Put a track the user added or removed in Review in the history. Reviewing is
    /// done one track after another, so those close together share an entry.
    pub fn record_review(&self, conn: &mut SqliteConnection, track: &Track, added: bool) {
        if let Err(e) = self.try_record_review(conn, track, added) {
            tracing::warn!("Could not add a reviewed track to the history: {e}");
        }
    }

    fn try_record_review(
        &self,
        conn: &mut SqliteConnection,
        track: &Track,
        added: bool,
    ) -> shared::types::SoundomeResult<()> {
        let since = chrono::Utc::now().naive_utc() - REVIEW_SITTING;
        let open = self
            .task_repo
            .get_all(conn)?
            .into_iter()
            .find(|t| t.task_type == TaskType::ReviewTracks)
            .filter(|t| t.updated_at.is_some_and(|at| at > since));
        let task = match open {
            Some(task) => task,
            None => self.task_repo.create(
                conn,
                &new_task(
                    TaskType::ReviewTracks,
                    TaskStatus::Completed,
                    serde_json::json!({}),
                    None,
                ),
            )?,
        };
        let mut stats = task.stats.unwrap_or_default();
        if added {
            stats.record(track);
        } else {
            stats.removed_tracks.push(TaskTrackValidation {
                track: track.display(),
                track_id: None,
                reason: None,
            });
        }
        let id = task.id.expect("persisted task must have an id");
        self.task_repo.update_stats(conn, id, &stats)
    }

    /// Create a new pending task that adds matched tracks to the library.
    pub fn create_match_approval(
        &self,
        conn: &mut SqliteConnection,
        track_ids: &[i32],
        from: Option<f64>,
    ) -> shared::types::SoundomeResult<Task> {
        let task = Task {
            id: None,
            task_type: TaskType::ApproveMatches,
            status: TaskStatus::Pending,
            payload: serde_json::json!({ "track_ids": track_ids, "from": from }).to_string(),
            label: Some("Add matched tracks".to_string()),
            progress: 0,
            total: Some(track_ids.len() as i32),
            error: None,
            stats: None,
            created_at: None,
            updated_at: None,
        };
        self.task_repo.create(conn, &task)
    }

    /// Create a new pending task for a playlist sync.
    pub fn create_playlist_sync(
        &self,
        conn: &mut SqliteConnection,
        url: &str,
        label: Option<String>,
    ) -> shared::types::SoundomeResult<Task> {
        self.create(
            conn,
            TaskType::SyncPlaylist,
            serde_json::json!({ "url": url }),
            label,
        )
    }

    /// Create a new pending task for an artist sync.
    pub fn create_artist_sync(
        &self,
        conn: &mut SqliteConnection,
        url: &str,
        label: Option<String>,
    ) -> shared::types::SoundomeResult<Task> {
        self.create(
            conn,
            TaskType::SyncArtist,
            serde_json::json!({ "url": url }),
            label,
        )
    }

    /// Create a new pending task for an album sync.
    pub fn create_album_sync(
        &self,
        conn: &mut SqliteConnection,
        url: &str,
        label: Option<String>,
    ) -> shared::types::SoundomeResult<Task> {
        self.create(
            conn,
            TaskType::SyncAlbum,
            serde_json::json!({ "url": url }),
            label,
        )
    }

    /// Create a new pending task for a batch ingest of all files in `ingest_dir`.
    pub fn create_ingest_dir(
        &self,
        conn: &mut SqliteConnection,
        ingest_dir: &str,
    ) -> shared::types::SoundomeResult<Task> {
        self.create(
            conn,
            TaskType::IngestDir,
            serde_json::json!({ "ingest_dir": ingest_dir }),
            Some(format!("Ingest: {ingest_dir}")),
        )
    }

    /// Create a pending task for a manually-triggered remote reference audit.
    pub fn create_reference_audit(
        &self,
        conn: &mut SqliteConnection,
    ) -> shared::types::SoundomeResult<Task> {
        self.create(
            conn,
            TaskType::ReferenceAudit,
            serde_json::json!({ "kind": "remote_reference_audit" }),
            Some("Remote reference audit".to_string()),
        )
    }

    pub fn set_running(
        &self,
        conn: &mut SqliteConnection,
        id: i32,
    ) -> shared::types::SoundomeResult<()> {
        self.task_repo.set_running(conn, id)
    }

    pub fn update_progress(
        &self,
        conn: &mut SqliteConnection,
        id: i32,
        progress: i32,
        total: i32,
    ) -> shared::types::SoundomeResult<()> {
        self.task_repo.update_progress(conn, id, progress, total)
    }

    pub fn set_completed(
        &self,
        conn: &mut SqliteConnection,
        id: i32,
    ) -> shared::types::SoundomeResult<()> {
        self.task_repo.set_completed(conn, id)
    }

    pub fn set_failed(
        &self,
        conn: &mut SqliteConnection,
        id: i32,
        error: &str,
    ) -> shared::types::SoundomeResult<()> {
        self.task_repo.set_failed(conn, id, error)
    }

    pub fn set_cancelled(
        &self,
        conn: &mut SqliteConnection,
        id: i32,
    ) -> shared::types::SoundomeResult<()> {
        self.task_repo.set_cancelled(conn, id)
    }

    /// The tasks a previous run left unfinished, in the order they were queued, back
    /// to pending so they can continue. The queue itself lives in memory.
    ///
    /// One that keeps being interrupted without getting anywhere may be what brings
    /// the server down, so it is given up on.
    pub fn take_unfinished(
        &self,
        conn: &mut SqliteConnection,
    ) -> shared::types::SoundomeResult<Vec<Task>> {
        let running = self
            .task_repo
            .get_by_status(conn, TaskStatus::Running.as_ref())?;
        let mut waiting = self
            .task_repo
            .get_by_status(conn, TaskStatus::Pending.as_ref())?;
        waiting.sort_by_key(|t| (t.updated_at, t.id));

        let mut unfinished = Vec::with_capacity(running.len() + waiting.len());
        for task in running {
            let Some(id) = task.id else { continue };
            let mut stats = task.stats.clone().unwrap_or_default();
            stats.restarts += 1;
            if stats.restarts > MAX_RESTARTS {
                self.task_repo
                    .set_failed(conn, id, "Interrupted by a server restart")?;
                continue;
            }
            self.task_repo.update_stats(conn, id, &stats)?;
            self.task_repo.set_pending(conn, id)?;
            unfinished.push(task);
        }
        unfinished.extend(waiting);
        Ok(unfinished)
    }

    /// Where a task continues: empty, unless a restart interrupted it.
    pub fn carried_over(&self, conn: &mut SqliteConnection, id: i32) -> TaskStats {
        self.task_repo
            .get_by_id(conn, id)
            .ok()
            .and_then(|task| task.stats)
            .map(TaskStats::carried_over)
            .unwrap_or_default()
    }

    /// Reset a task (Running or Failed) back to Pending so it can be re-executed.
    /// Progress is zeroed — already-processed tracks will be skipped automatically.
    pub fn reset_for_retry(
        &self,
        conn: &mut SqliteConnection,
        id: i32,
    ) -> shared::types::SoundomeResult<Task> {
        self.task_repo.reset_for_retry(conn, id)?;
        self.task_repo.get_by_id(conn, id)
    }

    pub fn count_by_status(
        &self,
        conn: &mut SqliteConnection,
        status: &str,
    ) -> shared::types::SoundomeResult<i64> {
        self.task_repo.count_by_status(conn, status)
    }

    /// Update the task label in-place (e.g. set to the fetched playlist/album/artist name).
    pub fn update_label(
        &self,
        conn: &mut SqliteConnection,
        id: i32,
        label: &str,
    ) -> shared::types::SoundomeResult<()> {
        self.task_repo.update_label(conn, id, label)
    }

    /// Persist live per-category stats (downloaded / to_validate / skipped / per-track errors).
    pub fn update_stats(
        &self,
        conn: &mut SqliteConnection,
        id: i32,
        stats: &shared::models::TaskStats,
    ) -> shared::types::SoundomeResult<()> {
        self.task_repo.update_stats(conn, id, stats)
    }
}
