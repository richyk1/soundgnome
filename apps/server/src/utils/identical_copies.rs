//! Merges copies of a song that have the very same audio. There is nothing to choose.

use diesel::SqliteConnection;
use domain::services::ServiceLayer;
use shared::{
    models::{Rating, TaskTrackValidation},
    types::SoundomeResult,
};

use crate::utils::match_approval::CHANGING;

/// Returns how many copies went.
pub async fn merge(services: &ServiceLayer, conn: &mut SqliteConnection) -> SoundomeResult<usize> {
    let mut gone = Vec::new();
    for copies in services.copies_service.identical(conn)? {
        let ids: Vec<i32> = copies.iter().filter_map(|t| t.id).collect();
        let Some((&keep, others)) = ids.split_first() else {
            continue;
        };
        let _turn = CHANGING.lock().await;
        let mut ratings = services.track_service.get_ratings(conn)?;
        ratings.retain(|(id, _)| ids.contains(id));
        let has = |rating: Rating| ratings.iter().any(|(_, r)| *r == rating);
        // Only the user knows which of the two is meant.
        if has(Rating::Liked) && has(Rating::Disliked) {
            continue;
        }
        for (&other, track) in others.iter().zip(&copies[1..]) {
            // One was removed or merged since they were compared.
            let there = [keep, other]
                .iter()
                .all(|id| services.track_service.get_by_id(conn, *id).is_ok());
            if !there {
                continue;
            }
            match services.download_service.keep_copy(conn, keep, other).await {
                Ok(_) => gone.push(TaskTrackValidation {
                    track: track.display(),
                    track_id: None,
                    reason: None,
                }),
                Err(e) => tracing::warn!("Could not merge tracks {keep} and {other}: {e}"),
            }
        }
        // It was about this very audio, whichever copy it was given to.
        if has(Rating::Disliked) {
            services
                .track_service
                .set_rating(conn, keep, Some(Rating::Disliked))?;
        }
    }
    let count = gone.len();
    if count > 0 {
        let label = match count {
            1 => "Merged an identical copy".to_string(),
            n => format!("Merged {n} identical copies"),
        };
        services.task_service.record_change(conn, label, gone);
    }
    Ok(count)
}
