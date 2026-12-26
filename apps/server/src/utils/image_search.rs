//! Looks up the artist icons or album covers the library is missing.

use std::sync::atomic::{AtomicBool, Ordering};

use diesel::SqliteConnection;
use domain::services::ServiceLayer;
use serde::{Deserialize, Serialize};
use shared::{
    errors::Error,
    models::{TaskStats, TaskTrackValidation},
    types::SoundomeResult,
};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageKind {
    Artists,
    Albums,
}

pub async fn run(
    services: &ServiceLayer,
    conn: &mut SqliteConnection,
    task_id: i32,
    kind: ImageKind,
    cancelled: &AtomicBool,
) -> SoundomeResult<()> {
    let missing: Vec<(i32, String)> = match kind {
        ImageKind::Artists => services
            .artist_service
            .get_all(conn)?
            .into_iter()
            .filter(|a| a.icon.is_none())
            .filter_map(|a| Some((a.id?, a.name)))
            .collect(),
        ImageKind::Albums => services
            .album_service
            .get_all(conn)?
            .into_iter()
            .filter(|a| a.cover.is_none())
            .filter_map(|a| Some((a.id?, a.title)))
            .collect(),
    };
    let total = missing.len() as i32;
    let tasks = &services.task_service;
    tasks.update_progress(conn, task_id, 0, total)?;

    let mut stats = TaskStats::default();
    for (done, (id, name)) in missing.into_iter().enumerate() {
        if cancelled.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        stats.current = Some(name.clone());
        tasks.update_stats(conn, task_id, &stats)?;
        let found = match kind {
            ImageKind::Artists => services
                .download_service
                .fetch_artist_icon_from_references(conn, id)
                .await
                .map(|found| found.is_some()),
            ImageKind::Albums => services
                .download_service
                .fetch_album_cover_from_references(conn, id)
                .await
                .map(|found| found.is_some()),
        };
        match found {
            Ok(true) => {
                stats.downloaded += 1;
                stats.added_tracks.push(TaskTrackValidation {
                    track: name,
                    track_id: None,
                    reason: None,
                });
            }
            Ok(false) => stats.skipped += 1,
            Err(e) => {
                tracing::debug!("No image for {kind:?} {id}: {e}");
                stats.skipped += 1;
            }
        }
        stats.current = None;
        tasks.update_stats(conn, task_id, &stats)?;
        tasks.update_progress(conn, task_id, done as i32 + 1, total)?;
    }
    Ok(())
}
