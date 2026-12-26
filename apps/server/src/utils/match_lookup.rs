//! Background lookup of metadata matches for tracks waiting in Review.
//!
//! The databases behind it are slow: MusicBrainz takes one request per second
//! and regularly turns requests away while busy. So matches are looked up ahead
//! of time and saved. One worker goes through the whole queue; another only
//! serves the tracks on the user's screen, so those never wait behind the rest.
//! Neither holds a pooled database connection while waiting on the network.
//!
//! Tracks filed as "no match" are checked after the possible matches, by their
//! audio only: that is quick, and a search by name already came up empty. Those
//! recognized move to the possible matches.
//!
//! Only complete answers are saved. If a provider failed, "nothing found" could
//! be wrong, so the track is tried again later.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use config::Config;
use diesel::{connection::SimpleConnection, SqliteConnection};
use domain::{
    ports::repositories::ReviewGroup,
    services::{download_service::MatchCandidate, match_service, ServiceLayer},
};
use shared::{models::Track, types::SoundomeResult};
use tagger::enricher::CandidateSearch;
use tokio::sync::Notify;

/// How long a request for visible tracks counts. The page repeats it while it
/// waits, so an old one means the user has moved on.
const WANTED_FOR: Duration = Duration::from_secs(15);
/// Pause before retrying a failed lookup, for a visible track and for the rest.
const RETRY_WANTED: Duration = Duration::from_secs(10);
const RETRY_QUEUE: Duration = Duration::from_secs(5 * 60);
/// Failed lookups in a row before the queue takes a break.
const MAX_FAILURES: u32 = 5;
const IDLE: Duration = Duration::from_secs(30);
/// How long the list of tracks to check again is used before it is read anew.
const RECHECK_LIST_FOR: Duration = Duration::from_secs(10 * 60);

struct Failed {
    at: Instant,
    /// What the providers that did answer had.
    candidates: Vec<MatchCandidate>,
}

#[derive(Default)]
struct State {
    wanted: Vec<i32>,
    wanted_at: Option<Instant>,
    running: HashSet<i32>,
    failed: HashMap<i32, Failed>,
    /// What the queue is looking up, for the user to see.
    current: Option<String>,
    /// The queue is taking a break because the providers are failing.
    resting: bool,
}

impl State {
    fn is_due(&self, id: i32, pause: Duration) -> bool {
        !self.running.contains(&id) && self.failed.get(&id).is_none_or(|f| f.at.elapsed() >= pause)
    }

    fn wanted_now(&self) -> bool {
        !self.wanted.is_empty() && self.wanted_at.is_some_and(|at| at.elapsed() < WANTED_FOR)
    }

    /// Whether a visible track is being looked up or could be right now.
    fn serving_visible(&self) -> bool {
        self.wanted_now()
            && self
                .wanted
                .iter()
                .any(|id| self.running.contains(id) || self.is_due(*id, RETRY_WANTED))
    }
}

#[derive(Default)]
pub struct MatchLookup {
    state: Mutex<State>,
    wake: Notify,
}

impl MatchLookup {
    pub fn start(services: Arc<ServiceLayer>) -> Arc<Self> {
        let lookup = Arc::new(Self::default());
        let handle = lookup.clone();
        std::thread::Builder::new()
            .name("soundome-match-lookup".to_string())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("failed to build match-lookup tokio runtime");
                runtime.block_on(async {
                    tokio::join!(
                        handle.serve_visible(&services),
                        handle.serve_queue(&services)
                    )
                });
            })
            .expect("failed to spawn match-lookup thread");
        lookup
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Look these tracks up next, in this order. Replaces the previous request,
    /// so tracks scrolled out of view give up their place.
    pub fn want(&self, ids: Vec<i32>) {
        {
            let mut state = self.state();
            state.wanted = ids;
            state.wanted_at = Some(Instant::now());
        }
        self.wake.notify_waiters();
    }

    /// The track the queue is on, and whether it is taking a break.
    pub fn activity(&self) -> (Option<String>, bool) {
        let state = self.state();
        (state.current.clone(), state.resting)
    }

    /// Partial result of a lookup that recently failed, if any.
    pub fn failed(&self, id: i32) -> Option<Vec<MatchCandidate>> {
        self.state().failed.get(&id).map(|f| f.candidates.clone())
    }

    /// Forget failures, so the tracks are looked up without a pause.
    pub fn clear_failed(&self, ids: &[i32]) {
        let mut state = self.state();
        for id in ids {
            state.failed.remove(id);
        }
    }

    fn take_wanted(&self) -> Option<i32> {
        let mut state = self.state();
        if !state.wanted_now() {
            return None;
        }
        let id = state
            .wanted
            .iter()
            .copied()
            .find(|id| state.is_due(*id, RETRY_WANTED))?;
        state.running.insert(id);
        Some(id)
    }

    async fn serve_visible(&self, services: &ServiceLayer) {
        let conn = &mut connect();
        loop {
            // Registered before looking for work, so a request arriving in between isn't missed.
            let woken = self.wake.notified();
            tokio::pin!(woken);
            woken.as_mut().enable();

            let Some(id) = self.take_wanted() else {
                let waiting = self.state().wanted_now();
                let pause = if waiting {
                    Duration::from_secs(2)
                } else {
                    IDLE
                };
                let _ = tokio::time::timeout(pause, woken).await;
                continue;
            };
            match services.track_service.get_by_id(conn, id) {
                Ok(track) => {
                    let search = match_service::search(&track).await;
                    self.finish(conn, services, &track, search);
                }
                // Removed since it was requested.
                Err(_) => {
                    self.state().running.remove(&id);
                }
            }
        }
    }

    async fn serve_queue(&self, services: &ServiceLayer) {
        let conn = &mut connect();
        let mut failures = 0;
        let mut recheck = Recheck::default();
        loop {
            match self.take_queued(conn, services, &mut recheck) {
                Ok(Some(track)) => {
                    self.state().current = Some(track.display());
                    let by_sound =
                        track.validation_reason.as_deref() == Some(ReviewGroup::NO_MATCH);
                    let search = if by_sound {
                        match_service::search_by_sound(&track).await
                    } else {
                        match_service::search(&track).await
                    };
                    self.state().current = None;
                    if self.finish(conn, services, &track, search) {
                        failures = 0;
                    } else {
                        failures += 1;
                    }
                    if failures >= MAX_FAILURES {
                        failures = 0;
                        tracing::info!("Match lookup: providers are failing, pausing the queue");
                        self.state().resting = true;
                        tokio::time::sleep(RETRY_QUEUE).await;
                        self.state().resting = false;
                    }
                }
                Ok(None) => tokio::time::sleep(IDLE).await,
                Err(e) => {
                    tracing::warn!("Match lookup: could not read the queue: {e}");
                    tokio::time::sleep(IDLE).await;
                }
            }
        }
    }

    /// The next track to look up ahead of time. Gives way to visible tracks and to
    /// running tasks, which share the same rate limits.
    fn take_queued(
        &self,
        conn: &mut SqliteConnection,
        services: &ServiceLayer,
        recheck: &mut Recheck,
    ) -> SoundomeResult<Option<Track>> {
        if self.state().serving_visible() || tasks_active(conn, services)? {
            return Ok(None);
        }
        if recheck.no_possible_at.is_none_or(|at| at.elapsed() >= IDLE) {
            let possible = services
                .match_service
                .unsaved(conn, ReviewGroup::Possible)?;
            if let Some(track) = possible.into_iter().find(|t| self.take(t, RETRY_QUEUE)) {
                return Ok(Some(track));
            }
            recheck.no_possible_at = Some(Instant::now());
        }

        if !tagger::enricher::recognizes_sound() {
            return Ok(None);
        }
        if recheck
            .read_at
            .is_none_or(|at| at.elapsed() >= RECHECK_LIST_FOR)
        {
            services.match_service.forget_resolved(conn)?;
            recheck.ids = services
                .match_service
                .unsaved(conn, ReviewGroup::NoMatch)?
                .iter()
                .filter_map(|t| t.id)
                .collect();
            recheck.read_at = Some(Instant::now());
        }
        while let Some(id) = recheck.ids.pop_front() {
            // Dealt with, or removed, since the list was read.
            let Ok(track) = services.track_service.get_by_id(conn, id) else {
                continue;
            };
            let waiting = track.needs_validation
                && track.validation_reason.as_deref() == Some(ReviewGroup::NO_MATCH);
            if waiting && self.take(&track, RETRY_QUEUE) {
                return Ok(Some(track));
            }
        }
        Ok(None)
    }

    /// Claim a track, unless it is being looked up or failed too recently.
    fn take(&self, track: &Track, pause: Duration) -> bool {
        let mut state = self.state();
        match track.id {
            Some(id) if state.is_due(id, pause) => state.running.insert(id),
            _ => false,
        }
    }

    /// Save a finished lookup. Returns whether every provider answered.
    fn finish(
        &self,
        conn: &mut SqliteConnection,
        services: &ServiceLayer,
        track: &Track,
        search: CandidateSearch,
    ) -> bool {
        let saved = search.complete
            && store(conn, services, track, &search.candidates)
                .inspect_err(|e| tracing::warn!("Match lookup: could not save matches: {e}"))
                .is_ok();

        let mut state = self.state();
        let Some(id) = track.id else {
            return saved;
        };
        state.running.remove(&id);
        if saved {
            state.failed.remove(&id);
        } else {
            state.failed.insert(
                id,
                Failed {
                    at: Instant::now(),
                    candidates: search.candidates,
                },
            );
        }
        saved
    }
}

/// Tracks filed as "no match" still to be checked again. There can be thousands,
/// so the list is kept instead of read for every lookup.
#[derive(Default)]
struct Recheck {
    ids: VecDeque<i32>,
    read_at: Option<Instant>,
    /// When no possible match was left to look up. They go first, but checking for
    /// new ones before every track would mean reading them all each time.
    no_possible_at: Option<Instant>,
}

fn store(
    conn: &mut SqliteConnection,
    services: &ServiceLayer,
    track: &Track,
    candidates: &[MatchCandidate],
) -> SoundomeResult<()> {
    // First, so that failing to save only means looking the track up once more.
    if let (Some(id), false) = (track.id, candidates.is_empty()) {
        services.match_service.promote(conn, id)?;
    }
    services.match_service.save(conn, track, candidates)
}

pub fn tasks_active(conn: &mut SqliteConnection, services: &ServiceLayer) -> SoundomeResult<bool> {
    Ok(services.task_service.count_by_status(conn, "Pending")?
        + services.task_service.count_by_status(conn, "Running")?
        > 0)
}

fn connect() -> SqliteConnection {
    let mut conn = database::init_connection(&Config::get().database.url);
    // Wait for other writers instead of failing at once.
    if let Err(e) = conn.batch_execute("PRAGMA busy_timeout = 10000;") {
        tracing::warn!("Match lookup: could not set the busy timeout: {e}");
    }
    conn
}
