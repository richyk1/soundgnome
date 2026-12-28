//! Adds many matched tracks to the library in one background task.

use std::sync::atomic::{AtomicBool, Ordering};

use diesel::SqliteConnection;
use domain::services::{
    download_service::MatchCandidate, match_service::Certain, track_service::ValidationPatch,
    ServiceLayer,
};
use shared::{
    errors::Error,
    models::{TaskTrackError, Track},
    types::SoundomeResult,
};

/// Held while the library changes. Two approvals at once would each create the artist
/// or album they share, and other changes would fail on a locked database.
pub static CHANGING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The details of a match, as an approval would set them.
fn patch_from(found: &MatchCandidate) -> ValidationPatch {
    let track = &found.track;
    ValidationPatch {
        title: Some(track.title.clone()),
        artists: Some(track.artists.iter().map(|a| a.name.clone()).collect()),
        album_title: track.album.as_ref().map(|a| a.title.clone()),
        genre: track.genre.clone(),
        date: track.date.clone(),
        track_number: track.track_number,
        disc_number: track.disc_number,
        label: track.label.clone(),
        cover: track.cover.clone(),
        provider_url: None,
    }
}

/// A track that fails, or was dealt with in the meantime, does not stop the rest.
pub async fn approve(
    services: &ServiceLayer,
    conn: &mut SqliteConnection,
    task_id: i32,
    track_ids: &[i32],
    certain: Certain,
    cancelled: &AtomicBool,
) -> SoundomeResult<()> {
    let total = track_ids.len() as i32;
    let mut stats = services.task_service.carried_over(conn, task_id);
    for &id in track_ids {
        if cancelled.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        // Added before a restart.
        if stats.has(id) {
            continue;
        }
        match services.match_service.certain_match_of(conn, id, certain)? {
            None => stats.skipped += 1,
            Some(found) => {
                stats.current = Some(found.track.display());
                services.task_service.update_stats(conn, task_id, &stats)?;
                match add(services, conn, id, Some(&found)).await {
                    Ok(Some(track)) => stats.record(&track),
                    Ok(None) => stats.skipped += 1,
                    Err(e) => {
                        tracing::warn!("Could not add matched track {id}: {e}");
                        stats.fail(TaskTrackError {
                            track: found.track.display(),
                            reason: e.to_string(),
                            track_id: Some(id),
                            provider_url: None,
                        });
                    }
                }
            }
        }
        services.task_service.update_stats(conn, task_id, &stats)?;
        services
            .task_service
            .update_progress(conn, task_id, stats.handled(), total)?;
    }
    Ok(())
}

/// Add a track with the details of a match, or with its own. `None` when it was dealt with
/// in the meantime.
pub async fn add(
    services: &ServiceLayer,
    conn: &mut SqliteConnection,
    id: i32,
    found: Option<&MatchCandidate>,
) -> SoundomeResult<Option<Track>> {
    let _turn = CHANGING.lock().await;
    let waiting = services.track_service.get_by_id(conn, id);
    if !waiting.is_ok_and(|t| t.needs_validation) {
        return Ok(None);
    }
    let patch = found.map(patch_from).unwrap_or_default();
    let track = services
        .download_service
        .finalize_validated_track(conn, id, patch)
        .await?;
    // Keeps the recording's permanent id, which also tells later copies apart.
    if let Some(recording) = found.and_then(|found| found.track.get_metadata()) {
        services.track_service.add_reference(conn, id, recording)?;
    }
    Ok(Some(track))
}
