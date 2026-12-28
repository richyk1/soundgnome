use chrono::NaiveDateTime;
use diesel::{
    BoolExpressionMethods, ExpressionMethods, JoinOnDsl, NullableExpressionMethods,
    OptionalExtension, QueryDsl, RunQueryDsl, SqliteConnection,
};
use domain::ports::repositories::{QueuedSong, SpotifyPace, SpotifyQueueRepository};
use shared::types::SoundomeResult;

use crate::{
    mappers::map_error,
    schema::{spotify_pace, spotify_queue, track},
};

#[derive(Default)]
pub struct DieselSpotifyQueueRepository {}

impl DieselSpotifyQueueRepository {
    pub fn new() -> Self {
        Self {}
    }
}

/// What is worth downloading: not a disliked track, nor better audio for one that is not
/// yet reviewed.
macro_rules! wanted {
    () => {
        spotify_queue::table
            .left_join(track::table.on(spotify_queue::track_id.eq(track::id.nullable())))
            .filter(
                spotify_queue::track_id.is_null().or(track::needs_validation
                    .nullable()
                    .eq(false)
                    .or(track::file_path.is_null())
                    .and(track::rating.is_null().or(track::rating.ne("disliked")))),
            )
    };
}

impl SpotifyQueueRepository for DieselSpotifyQueueRepository {
    fn add(&self, conn: &mut SqliteConnection, song: &QueuedSong) -> SoundomeResult<()> {
        diesel::insert_into(spotify_queue::table)
            .values((
                spotify_queue::url.eq(&song.url),
                spotify_queue::title.eq(&song.title),
                spotify_queue::rank.eq(song.rank),
                spotify_queue::track_id.eq(song.track_id),
                spotify_queue::playlist_id.eq(song.playlist_id),
                spotify_queue::position.eq(song.position),
            ))
            .on_conflict(spotify_queue::url)
            .do_update()
            .set((
                song.position.map(|at| spotify_queue::position.eq(at)),
                song.track_id.map(|id| spotify_queue::track_id.eq(id)),
                // Something to set, whatever the song brings.
                spotify_queue::title.eq(&song.title),
            ))
            .execute(conn)
            .map_err(map_error)?;
        Ok(())
    }

    fn waits(&self, conn: &mut SqliteConnection, url: &str) -> SoundomeResult<bool> {
        let there = spotify_queue::table.filter(spotify_queue::url.eq(url));
        diesel::select(diesel::dsl::exists(there))
            .get_result(conn)
            .map_err(map_error)
    }

    fn keep_only(
        &self,
        conn: &mut SqliteConnection,
        playlist_id: i32,
        urls: &[String],
    ) -> SoundomeResult<()> {
        diesel::delete(
            spotify_queue::table
                .filter(spotify_queue::playlist_id.eq(playlist_id))
                .filter(spotify_queue::url.ne_all(urls)),
        )
        .execute(conn)
        .map_err(map_error)?;
        Ok(())
    }

    fn next(
        &self,
        conn: &mut SqliteConnection,
        now: NaiveDateTime,
    ) -> SoundomeResult<Option<QueuedSong>> {
        type Row = (
            i32,
            String,
            String,
            i32,
            Option<i32>,
            Option<i32>,
            Option<i32>,
            i32,
        );
        let row: Option<Row> = wanted!()
            .filter(
                spotify_queue::try_after
                    .is_null()
                    .or(spotify_queue::try_after.le(now)),
            )
            .order((
                spotify_queue::rank,
                spotify_queue::position,
                spotify_queue::id,
            ))
            .select((
                spotify_queue::id,
                spotify_queue::url,
                spotify_queue::title,
                spotify_queue::rank,
                spotify_queue::track_id,
                spotify_queue::playlist_id,
                spotify_queue::position,
                spotify_queue::tries,
            ))
            .first(conn)
            .optional()
            .map_err(map_error)?;
        Ok(row.map(
            |(id, url, title, rank, track_id, playlist_id, position, tries)| QueuedSong {
                id: Some(id),
                url,
                title,
                rank,
                track_id,
                playlist_id,
                position,
                tries,
            },
        ))
    }

    fn postpone(
        &self,
        conn: &mut SqliteConnection,
        id: i32,
        tries: i32,
        until: NaiveDateTime,
    ) -> SoundomeResult<()> {
        diesel::update(spotify_queue::table.find(id))
            .set((
                spotify_queue::tries.eq(tries),
                spotify_queue::try_after.eq(until),
            ))
            .execute(conn)
            .map_err(map_error)?;
        Ok(())
    }

    fn remove(&self, conn: &mut SqliteConnection, id: i32) -> SoundomeResult<()> {
        diesel::delete(spotify_queue::table.find(id))
            .execute(conn)
            .map_err(map_error)?;
        Ok(())
    }

    fn count(&self, conn: &mut SqliteConnection) -> SoundomeResult<i64> {
        wanted!().count().get_result(conn).map_err(map_error)
    }

    fn pace(&self, conn: &mut SqliteConnection) -> SoundomeResult<SpotifyPace> {
        let (night, plan, failures, resting_until, error): (String, String, _, _, _) =
            spotify_pace::table
                .select((
                    spotify_pace::night,
                    spotify_pace::plan,
                    spotify_pace::failures,
                    spotify_pace::resting_until,
                    spotify_pace::error,
                ))
                .first(conn)
                .map_err(map_error)?;
        Ok(SpotifyPace {
            night,
            // Unreadable is as good as none: a new one is drawn the next night.
            plan: serde_json::from_str(&plan).unwrap_or_default(),
            failures,
            resting_until,
            error,
        })
    }

    fn set_pace(&self, conn: &mut SqliteConnection, pace: &SpotifyPace) -> SoundomeResult<()> {
        diesel::update(spotify_pace::table)
            .set((
                spotify_pace::night.eq(&pace.night),
                spotify_pace::plan.eq(serde_json::json!(pace.plan).to_string()),
                spotify_pace::failures.eq(pace.failures),
                spotify_pace::resting_until.eq(pace.resting_until),
                spotify_pace::error.eq(&pace.error),
            ))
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

    fn song(url: &str, rank: i32, track_id: Option<i32>, position: Option<i32>) -> QueuedSong {
        QueuedSong {
            id: None,
            url: url.to_string(),
            title: url.to_string(),
            rank,
            track_id,
            playlist_id: track_id.is_none().then_some(1),
            position,
            tries: 0,
        }
    }

    #[test]
    fn hands_out_what_is_still_wanted_in_order() {
        let mut conn = SqliteConnection::establish(":memory:").unwrap();
        let conn = &mut conn;
        conn.run_pending_migrations(crate::MIGRATIONS).unwrap();
        conn.batch_execute(
            "INSERT INTO playlist (id, name, source) VALUES (1, 'Liked', 'Spotify');
             INSERT INTO track (id, title, needs_validation, rating, file_path) VALUES
                (1, 'liked', 0, 'liked', 'a'), (2, 'plain', 0, NULL, 'b'),
                (3, 'in review', 1, NULL, 'c'), (4, 'disliked', 0, 'disliked', 'd'),
                (5, 'blocked', 1, NULL, NULL), (6, 'blocked, disliked', 1, 'disliked', NULL);",
        )
        .unwrap();
        let repo = DieselSpotifyQueueRepository::new();
        for song in [
            song("plain", 3, Some(2), None),
            song("review", 1, Some(3), None),
            song("disliked", 1, Some(4), None),
            song("blocked", 2, Some(5), None),
            song("blocked, disliked", 2, Some(6), None),
            song("second", 2, None, Some(5)),
            song("newest", 2, None, Some(0)),
            song("unliked", 2, None, Some(1)),
            song("liked", 1, Some(1), None),
        ] {
            repo.add(conn, &song).unwrap();
        }
        // The playlist doesn't have it anymore. Better audio is not part of a playlist.
        repo.keep_only(conn, 1, &["second".into(), "newest".into()])
            .unwrap();
        assert_eq!(repo.count(conn).unwrap(), 5);

        let now = chrono::Utc::now().naive_utc();
        let later = now + chrono::Duration::days(1);
        let mut order = Vec::new();
        while let Some(next) = repo.next(conn, now).unwrap() {
            repo.postpone(conn, next.id.unwrap(), 1, later).unwrap();
            order.push(next.url);
        }
        assert_eq!(order, ["liked", "blocked", "newest", "second", "plain"]);
        // A sync that finds it again doesn't make it due any sooner.
        repo.add(conn, &song("newest", 2, None, Some(3))).unwrap();
        assert!(repo.next(conn, now).unwrap().is_none());
        assert_eq!(repo.next(conn, later).unwrap().unwrap().url, "liked");
    }
}
