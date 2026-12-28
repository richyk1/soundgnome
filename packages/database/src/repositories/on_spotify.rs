use chrono::Utc;
use diesel::{
    dsl::{exists, not},
    BoolExpressionMethods, ExpressionMethods, NullableExpressionMethods, QueryDsl, RunQueryDsl,
    SqliteConnection, TextExpressionMethods,
};
use domain::ports::repositories::{OnSpotifyRepository, ReviewGroup};
use shared::types::SoundomeResult;

use crate::{
    mappers::map_error,
    schema::{on_spotify, track, track_ref},
};

#[derive(Default)]
pub struct DieselOnSpotifyRepository {}

impl DieselOnSpotifyRepository {
    pub fn new() -> Self {
        Self {}
    }
}

impl OnSpotifyRepository for DieselOnSpotifyRepository {
    fn unchecked(&self, conn: &mut SqliteConnection) -> SoundomeResult<Vec<i32>> {
        let checked = on_spotify::table.filter(on_spotify::track_id.eq(track::id));
        let from_spotify = track_ref::table
            .filter(track_ref::track_id.eq(track::id))
            .filter(track_ref::platform.eq("spotify"));
        let reasons = [ReviewGroup::NO_MATCH, ReviewGroup::PARTIAL_MATCH];
        track::table
            .filter(track::needs_validation.eq(true))
            .filter(track::validation_reason.eq_any(reasons))
            .filter(
                track::file_path
                    .is_not_null()
                    .and(track::file_path.not_like("%.flac"))
                    .and(track::file_path.not_like("%.wav")),
            )
            .filter(track::rating.is_null().or(track::rating.ne("disliked")))
            .filter(not(exists(checked)))
            .filter(not(exists(from_spotify)))
            .order((
                track::validation_reason
                    .assume_not_null()
                    .ne(ReviewGroup::NO_MATCH),
                track::id,
            ))
            .select(track::id)
            .load(conn)
            .map_err(map_error)
    }

    fn save(
        &self,
        conn: &mut SqliteConnection,
        track_id: i32,
        found: Option<&str>,
    ) -> SoundomeResult<()> {
        diesel::replace_into(on_spotify::table)
            .values((
                on_spotify::track_id.eq(track_id),
                on_spotify::found.eq(found),
                on_spotify::checked_at.eq(Utc::now().naive_utc()),
            ))
            .execute(conn)
            .map_err(map_error)?;
        Ok(())
    }

    fn found(
        &self,
        conn: &mut SqliteConnection,
        ids: &[i32],
    ) -> SoundomeResult<Vec<(i32, String)>> {
        on_spotify::table
            .filter(on_spotify::track_id.eq_any(ids))
            .filter(on_spotify::found.is_not_null())
            .select((on_spotify::track_id, on_spotify::found.assume_not_null()))
            .load(conn)
            .map_err(map_error)
    }
}

#[cfg(test)]
mod tests {
    use diesel::{connection::SimpleConnection as _, Connection as _};
    use diesel_migrations::MigrationHarness as _;

    use super::*;

    #[test]
    fn looks_once_for_what_could_sound_better() {
        let conn = &mut SqliteConnection::establish(":memory:").unwrap();
        conn.run_pending_migrations(crate::MIGRATIONS).unwrap();
        conn.batch_execute(
            "INSERT INTO track (id, title, needs_validation, validation_reason, file_path, rating)
             VALUES (1, 'with a match', 1, 'metadata_partial_match', 'a.m4a', NULL),
                (2, 'without', 1, 'metadata_no_match', 'b.m4a', NULL),
                (3, 'lossless', 1, 'metadata_no_match', 'c.flac', NULL),
                (4, 'blocked', 1, 'soundcloud_drm_protected', NULL, NULL),
                (5, 'disliked', 1, 'metadata_no_match', 'd.m4a', 'disliked'),
                (6, 'in the library', 0, NULL, 'e.m4a', NULL),
                (7, 'from Spotify', 1, 'metadata_no_match', 'f.ogg', NULL);
             INSERT INTO track_ref (type, platform, track_id) VALUES ('source', 'spotify', 7);",
        )
        .unwrap();
        let repo = DieselOnSpotifyRepository::new();
        assert_eq!(repo.unchecked(conn).unwrap(), [2, 1]);
        repo.save(conn, 2, Some("{}")).unwrap();
        repo.save(conn, 1, None).unwrap();
        assert!(repo.unchecked(conn).unwrap().is_empty());
        assert_eq!(repo.found(conn, &[1, 2]).unwrap(), [(2, "{}".to_string())]);
    }
}
