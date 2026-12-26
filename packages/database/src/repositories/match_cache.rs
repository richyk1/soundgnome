use diesel::{ExpressionMethods, QueryDsl, RunQueryDsl, SqliteConnection};
use domain::ports::repositories::{MatchCacheEntry, MatchCacheRepository, ReviewGroup};
use shared::types::SoundomeResult;

use crate::{mappers::map_error, schema};

#[derive(Default)]
pub struct DieselMatchCacheRepository {}

impl DieselMatchCacheRepository {
    pub fn new() -> Self {
        Self {}
    }
}

impl MatchCacheRepository for DieselMatchCacheRepository {
    fn get(
        &self,
        conn: &mut SqliteConnection,
        track_ids: &[i32],
    ) -> SoundomeResult<Vec<MatchCacheEntry>> {
        let rows: Vec<(i32, String, String)> = schema::match_cache::table
            .filter(schema::match_cache::track_id.eq_any(track_ids))
            .select((
                schema::match_cache::track_id,
                schema::match_cache::lookup_key,
                schema::match_cache::candidates,
            ))
            .load(conn)
            .map_err(map_error)?;
        Ok(rows
            .into_iter()
            .map(|(track_id, lookup_key, candidates)| MatchCacheEntry {
                track_id,
                lookup_key,
                candidates,
            })
            .collect())
    }

    fn save(&self, conn: &mut SqliteConnection, entry: &MatchCacheEntry) -> SoundomeResult<()> {
        diesel::replace_into(schema::match_cache::table)
            .values((
                schema::match_cache::track_id.eq(entry.track_id),
                schema::match_cache::lookup_key.eq(&entry.lookup_key),
                schema::match_cache::candidates.eq(&entry.candidates),
            ))
            .execute(conn)
            .map_err(map_error)?;
        Ok(())
    }

    fn delete(&self, conn: &mut SqliteConnection, track_ids: &[i32]) -> SoundomeResult<()> {
        diesel::delete(
            schema::match_cache::table.filter(schema::match_cache::track_id.eq_any(track_ids)),
        )
        .execute(conn)
        .map_err(map_error)?;
        Ok(())
    }

    fn count_unchecked_no_match(&self, conn: &mut SqliteConnection) -> SoundomeResult<i64> {
        schema::track::table
            .filter(schema::track::needs_validation.eq(true))
            .filter(schema::track::validation_reason.eq(ReviewGroup::NO_MATCH))
            .filter(
                schema::track::id
                    .ne_all(schema::match_cache::table.select(schema::match_cache::track_id)),
            )
            .count()
            .get_result(conn)
            .map_err(map_error)
    }

    fn delete_resolved(&self, conn: &mut SqliteConnection) -> SoundomeResult<usize> {
        let pending = schema::track::table
            .filter(schema::track::needs_validation.eq(true))
            .select(schema::track::id);
        diesel::delete(
            schema::match_cache::table.filter(schema::match_cache::track_id.ne_all(pending)),
        )
        .execute(conn)
        .map_err(map_error)
    }

    fn auto_approve_from(&self, conn: &mut SqliteConnection) -> SoundomeResult<Option<f64>> {
        schema::match_settings::table
            .select(schema::match_settings::auto_approve_from)
            .first(conn)
            .map_err(map_error)
    }

    fn set_auto_approve_from(
        &self,
        conn: &mut SqliteConnection,
        from: Option<f64>,
    ) -> SoundomeResult<()> {
        diesel::update(schema::match_settings::table)
            .set(schema::match_settings::auto_approve_from.eq(from))
            .execute(conn)
            .map_err(map_error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use diesel::{connection::SimpleConnection, Connection};
    use diesel_migrations::MigrationHarness;

    use super::*;

    #[test]
    fn replaces_and_drops_entries_of_resolved_tracks() {
        let mut conn = SqliteConnection::establish(":memory:").unwrap();
        conn.run_pending_migrations(crate::MIGRATIONS).unwrap();
        conn.batch_execute(
            "INSERT INTO track (id, title, needs_validation) VALUES (1, 'a', 1), (2, 'b', 0);",
        )
        .unwrap();
        let repo = DieselMatchCacheRepository::new();
        for (track_id, lookup_key) in [(1, "old"), (1, "new"), (2, "done"), (3, "deleted")] {
            let entry = MatchCacheEntry {
                track_id,
                lookup_key: lookup_key.to_string(),
                candidates: "[]".to_string(),
            };
            repo.save(&mut conn, &entry).unwrap();
        }

        assert_eq!(repo.delete_resolved(&mut conn).unwrap(), 2);
        let left = repo.get(&mut conn, &[1, 2, 3]).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].lookup_key, "new");
    }
}
