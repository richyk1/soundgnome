//! Downloads from Spotify, spread over the night.
//!
//! They use the user's own account, and many at once could get it blocked. So
//! whatever a sync finds waits here, and a few songs are downloaded every night at
//! random times. After an error everything rests, longer with every one in a row.

use std::sync::Arc;

use chrono::{DateTime, Duration, Local, NaiveDateTime, NaiveTime, TimeZone, Utc};
use diesel::SqliteConnection;
use rand::Rng;
use shared::{errors::Error, types::SoundomeResult};

use crate::ports::repositories::{QueuedSong, SpotifyPace, SpotifyQueueRepository};

pub const SONGS_A_NIGHT: usize = 24;
/// From midnight, in the time of the server.
const NIGHT_HOURS: i64 = 8;
/// Least time between two songs.
pub const MIN_GAP_MINUTES: i64 = 5;

/// What the user sees of the queue.
pub struct SpotifyQueueStatus {
    pub waiting: i64,
    /// The next time drawn for this night, if it isn't over.
    pub next_at: Option<NaiveDateTime>,
    pub resting_until: Option<NaiveDateTime>,
    /// What went wrong last, while it rests.
    pub error: Option<String>,
}

pub struct SpotifyQueueService {
    repo: Arc<dyn SpotifyQueueRepository + Send + Sync>,
}

impl SpotifyQueueService {
    pub fn new(repo: Arc<dyn SpotifyQueueRepository + Send + Sync>) -> Self {
        Self { repo }
    }

    pub fn add(&self, conn: &mut SqliteConnection, song: &QueuedSong) -> SoundomeResult<()> {
        self.repo.add(conn, song)
    }

    /// Forget songs that waited for this playlist, but aren't in it anymore.
    pub fn keep_only(
        &self,
        conn: &mut SqliteConnection,
        playlist_id: i32,
        urls: &[String],
    ) -> SoundomeResult<()> {
        self.repo.keep_only(conn, playlist_id, urls)
    }

    /// Tonight's date and the times for its songs, drawn when the night begins.
    pub fn tonight(
        &self,
        conn: &mut SqliteConnection,
    ) -> SoundomeResult<(String, Vec<NaiveDateTime>)> {
        let today = Local::now().date_naive();
        let night = today.to_string();
        let mut pace = self.repo.pace(conn)?;
        if pace.night != night {
            let start = Local
                .from_local_datetime(&today.and_time(NaiveTime::MIN))
                .earliest()
                .unwrap_or_else(Local::now);
            pace.night = night;
            pace.plan = draw(start.with_timezone(&Utc), &mut rand::thread_rng());
            self.repo.set_pace(conn, &pace)?;
        }
        Ok((pace.night, pace.plan))
    }

    pub fn is_resting(&self, conn: &mut SqliteConnection) -> SoundomeResult<bool> {
        let until = self.repo.pace(conn)?.resting_until;
        Ok(until.is_some_and(|until| until > Utc::now().naive_utc()))
    }

    pub fn next(&self, conn: &mut SqliteConnection) -> SoundomeResult<Option<QueuedSong>> {
        self.repo.next(conn, Utc::now().naive_utc())
    }

    /// Nothing left to do for this song.
    pub fn remove(&self, conn: &mut SqliteConnection, song: &QueuedSong) -> SoundomeResult<()> {
        song.id.map_or(Ok(()), |id| self.repo.remove(conn, id))
    }

    /// Spotify answered as it should, so the next error starts with a short rest again.
    pub fn went_well(&self, conn: &mut SqliteConnection) -> SoundomeResult<()> {
        let pace = self.repo.pace(conn)?;
        self.repo.set_pace(
            conn,
            &SpotifyPace {
                failures: 0,
                resting_until: None,
                error: None,
                ..pace
            },
        )
    }

    /// Rest after an error, and try this song after the others. Returns until when.
    pub fn failed(
        &self,
        conn: &mut SqliteConnection,
        song: &QueuedSong,
        error: &Error,
    ) -> SoundomeResult<NaiveDateTime> {
        let error = error.to_string();
        let about_account = is_about_account(&error);
        let mut pace = self.repo.pace(conn)?;
        pace.failures += 1;
        let now = Utc::now().naive_utc();
        let until = now + rest(pace.failures, about_account, &mut rand::thread_rng());
        pace.resting_until = Some(until);
        pace.error = Some(error);
        self.repo.set_pace(conn, &pace)?;

        if let Some(id) = song.id {
            // Refusing the account says nothing about the song.
            let tries = song.tries + i32::from(!about_account);
            let days = match tries {
                0 | 1 => 1,
                2 => 7,
                _ => 30,
            };
            self.repo
                .postpone(conn, id, tries, now + Duration::days(days))?;
        }
        Ok(until)
    }

    pub fn status(&self, conn: &mut SqliteConnection) -> SoundomeResult<SpotifyQueueStatus> {
        let now = Utc::now().naive_utc();
        let pace = self.repo.pace(conn)?;
        let resting_until = pace.resting_until.filter(|until| *until > now);
        let from = resting_until.unwrap_or(now);
        Ok(SpotifyQueueStatus {
            waiting: self.repo.count(conn)?,
            next_at: pace.plan.into_iter().find(|at| *at > from),
            error: pace.error.filter(|_| resting_until.is_some()),
            resting_until,
        })
    }
}

/// Random times in the night that starts at `start`, in order.
fn draw(start: DateTime<Utc>, rng: &mut impl Rng) -> Vec<NaiveDateTime> {
    let gap = MIN_GAP_MINUTES * 60;
    let room = NIGHT_HOURS * 3600 - gap * SONGS_A_NIGHT as i64;
    let mut offsets: Vec<i64> = (0..SONGS_A_NIGHT).map(|_| rng.gen_range(0..room)).collect();
    offsets.sort_unstable();
    offsets
        .into_iter()
        .zip(0..)
        .map(|(offset, i)| (start + Duration::seconds(offset + gap * i)).naive_utc())
        .collect()
}

/// Whether Spotify has a problem with the account or how much it asks, rather than
/// with one song.
fn is_about_account(error: &str) -> bool {
    let error = error.to_lowercase();
    ["rate limit", "429", "403", "401", "login", "credentials"]
        .iter()
        .any(|sign| error.contains(sign))
}

/// How long to leave Spotify alone after this many errors in a row. Never exactly the
/// same.
fn rest(failures: i32, about_account: bool, rng: &mut impl Rng) -> Duration {
    const HOURS: [i64; 6] = [1, 4, 12, 24, 48, 96];
    const A_DAY: usize = 3;
    let step = usize::try_from(failures - 1).unwrap_or(0) + if about_account { A_DAY } else { 0 };
    let hours = HOURS[step.min(HOURS.len() - 1)];
    Duration::minutes(hours * rng.gen_range(50..=80))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_night_is_spread_out_and_never_the_same() {
        let start = Utc::now();
        let rng = &mut rand::thread_rng();
        let night = draw(start, rng);
        assert_eq!(night.len(), SONGS_A_NIGHT);
        assert!(night[0] >= start.naive_utc());
        assert!(night[SONGS_A_NIGHT - 1] < (start + Duration::hours(NIGHT_HOURS)).naive_utc());
        assert!(night
            .windows(2)
            .all(|two| two[1] - two[0] >= Duration::minutes(MIN_GAP_MINUTES)));
        assert_ne!(night, draw(start, rng));
    }

    #[test]
    fn rests_longer_after_every_error() {
        let rng = &mut rand::thread_rng();
        let hours = |d: Duration| d.num_minutes() as f64 / 60.0;
        assert!((0.8..1.4).contains(&hours(rest(1, false, rng))));
        assert!((3.3..5.4).contains(&hours(rest(2, false, rng))));
        assert!((20.0..32.1).contains(&hours(rest(1, true, rng))));
        assert!((80.0..128.1).contains(&hours(rest(50, true, rng))));
    }

    #[test]
    fn tells_a_blocked_account_from_a_missing_song() {
        for about_account in [
            "SpotiRip Lossless failed: Spotify is rate limiting this account",
            "SpotiRip Lossless failed: Spotify login: bad credentials",
        ] {
            assert!(is_about_account(about_account), "{about_account}");
        }
        assert!(!is_about_account("no audio candidate is available"));
    }
}
