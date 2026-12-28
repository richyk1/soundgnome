//! Deletes artists and albums that nothing belongs to anymore. There is nothing to choose.

use std::{sync::Arc, time::Duration};

use config::Config;
use diesel::SqliteConnection;
use domain::{ports::repositories::EmptyEntries, services::ServiceLayer};
use shared::types::SoundomeResult;

use crate::utils::{match_approval::CHANGING, match_lookup::tasks_active};

const EVERY: Duration = Duration::from_secs(10 * 60);

pub fn start(services: Arc<ServiceLayer>) {
    std::thread::Builder::new()
        .name("soundome-empty-entries".to_string())
        .spawn(move || {
            let conn = &mut database::init_connection(&Config::get().database.url);
            let mut seen = EmptyEntries::default();
            loop {
                match look(&services, conn, &seen) {
                    Ok(Some(found)) => seen = found,
                    Ok(None) => {}
                    Err(e) => tracing::warn!("Could not delete empty artists and albums: {e}"),
                }
                std::thread::sleep(EVERY);
            }
        })
        .expect("failed to spawn empty-entries thread");
}

/// Deletes what was empty the last time too: a new artist is there just before its first
/// track is. Returns what is empty now, or nothing when it isn't the time to look.
fn look(
    services: &ServiceLayer,
    conn: &mut SqliteConnection,
    seen: &EmptyEntries,
) -> SoundomeResult<Option<EmptyEntries>> {
    let _turn = CHANGING.blocking_lock();
    if tasks_active(conn, services)? {
        return Ok(None);
    }
    let found = services.data_quality_service.delete_empty(conn, seen)?;
    Ok(Some(found))
}
