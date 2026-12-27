use chrono::Utc;
use diesel::{
    sql_query,
    sql_types::{Integer, Text},
    ExpressionMethods, OptionalExtension, QueryDsl, QueryableByName, RunQueryDsl, SqliteConnection,
};
use domain::ports::repositories::{FreeVersion, FreeVersionRepository};
use shared::types::SoundomeResult;

use crate::{mappers::map_error, schema::free_version};

#[derive(Default)]
pub struct DieselFreeVersionRepository {}

impl DieselFreeVersionRepository {
    pub fn new() -> Self {
        Self {}
    }
}

type Row = (i32, String, Option<String>, Option<String>, bool);

const COLUMNS: (
    free_version::track_id,
    free_version::outcome,
    free_version::url,
    free_version::file_name,
    free_version::same_recording,
) = (
    free_version::track_id,
    free_version::outcome,
    free_version::url,
    free_version::file_name,
    free_version::same_recording,
);

fn from_row((track_id, outcome, url, file_name, same_recording): Row) -> FreeVersion {
    FreeVersion {
        track_id,
        outcome,
        url,
        file_name,
        same_recording,
    }
}

#[derive(QueryableByName)]
struct Unchecked {
    #[diesel(sql_type = Integer)]
    track_id: i32,
    #[diesel(sql_type = Text)]
    soundcloud_id: String,
}

impl FreeVersionRepository for DieselFreeVersionRepository {
    fn unchecked(
        &self,
        conn: &mut SqliteConnection,
        limit: i32,
    ) -> SoundomeResult<Vec<(i32, String)>> {
        let rows: Vec<Unchecked> = sql_query(
            "SELECT t.id AS track_id, MIN(r.external_id) AS soundcloud_id
             FROM track t
             JOIN track_ref r ON r.track_id = t.id AND r.platform = 'soundcloud'
                 AND r.external_id IS NOT NULL
             LEFT JOIN free_version f ON f.track_id = t.id
             WHERE t.needs_validation = 0 AND t.file_path IS NOT NULL
                 AND (t.rating IS NULL OR t.rating <> 'disliked')
                 AND (f.track_id IS NULL
                     OR (f.outcome = 'failed' AND f.checked_at < datetime('now', '-7 days'))
                     OR (f.outcome IN ('no_link', 'unavailable')
                         AND f.checked_at < datetime('now', '-90 days')))
             GROUP BY t.id
             ORDER BY t.rating = 'liked' DESC, t.id DESC
             LIMIT ?",
        )
        .bind::<Integer, _>(limit)
        .load(conn)
        .map_err(map_error)?;
        Ok(rows
            .into_iter()
            .map(|row| (row.track_id, row.soundcloud_id))
            .collect())
    }

    fn save(&self, conn: &mut SqliteConnection, version: &FreeVersion) -> SoundomeResult<()> {
        diesel::replace_into(free_version::table)
            .values((
                free_version::track_id.eq(version.track_id),
                free_version::outcome.eq(&version.outcome),
                free_version::url.eq(&version.url),
                free_version::file_name.eq(&version.file_name),
                free_version::same_recording.eq(version.same_recording),
                free_version::checked_at.eq(Utc::now().naive_utc()),
            ))
            .execute(conn)
            .map_err(map_error)?;
        Ok(())
    }

    fn get(
        &self,
        conn: &mut SqliteConnection,
        track_id: i32,
    ) -> SoundomeResult<Option<FreeVersion>> {
        Ok(free_version::table
            .find(track_id)
            .select(COLUMNS)
            .first::<Row>(conn)
            .optional()
            .map_err(map_error)?
            .map(from_row))
    }

    fn offered(&self, conn: &mut SqliteConnection) -> SoundomeResult<Vec<FreeVersion>> {
        let rows: Vec<Row> = free_version::table
            .filter(free_version::outcome.eq(FreeVersion::OFFERED))
            .order(free_version::track_id)
            .select(COLUMNS)
            .load(conn)
            .map_err(map_error)?;
        Ok(rows.into_iter().map(from_row).collect())
    }
}

#[cfg(test)]
mod tests {
    use diesel::{connection::SimpleConnection, Connection};
    use diesel_migrations::MigrationHarness;

    use super::*;

    #[test]
    fn looks_once_and_again_much_later() {
        let mut conn = SqliteConnection::establish(":memory:").unwrap();
        conn.run_pending_migrations(crate::MIGRATIONS).unwrap();
        conn.batch_execute(
            "INSERT INTO track (id, title, needs_validation, file_path, rating) VALUES
                 (1, 'new', 0, 'a', NULL), (2, 'liked', 0, 'a', 'liked'), (3, 'review', 1, 'a', NULL),
                 (4, 'disliked', 0, 'a', 'disliked'), (5, 'declined', 0, 'a', NULL),
                 (6, 'no link lately', 0, 'a', NULL), (7, 'no link long ago', 0, 'a', NULL),
                 (8, 'from elsewhere', 0, 'a', NULL);
             INSERT INTO track_ref (track_id, type, platform, external_id)
                 SELECT id, 'source', 'soundcloud', 's' || id FROM track WHERE id < 8;
             INSERT INTO free_version (track_id, outcome, checked_at) VALUES
                 (5, 'declined', '2020-01-01 00:00:00'), (6, 'no_link', datetime('now')),
                 (7, 'no_link', '2020-01-01 00:00:00');",
        )
        .unwrap();
        let repo = DieselFreeVersionRepository::new();
        let ids = |conn: &mut SqliteConnection| -> Vec<i32> {
            let found = repo.unchecked(conn, 50).unwrap();
            found.into_iter().map(|(id, _)| id).collect()
        };
        assert_eq!(ids(&mut conn), [2, 7, 1]);
        // Saving it now makes it recent.
        repo.save(&mut conn, &FreeVersion::without_file(7, "no_link", None))
            .unwrap();
        assert_eq!(ids(&mut conn), [2, 1]);
    }
}
