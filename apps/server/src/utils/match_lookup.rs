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
use diesel::SqliteConnection;
use domain::{
    ports::repositories::{QueuedSong, ReviewGroup},
    services::{
        download_service::MatchCandidate,
        match_service::{self, Certain},
        ServiceLayer,
    },
};
use shared::{
    models::{Rating, TaskTrackValidation, TaskType, Track},
    types::SoundomeResult,
};
use tagger::enricher::CandidateSearch;
use tokio::sync::Notify;

use crate::utils::{
    identical_copies,
    match_approval::{self, CHANGING},
    task_executor::{TaskExecutor, Work},
};

/// How long a request for visible tracks counts. The page repeats it while it
/// waits, so an old one means the user has moved on.
const WANTED_FOR: Duration = Duration::from_secs(15);
/// Pause before retrying a failed lookup, for a visible track and for the rest.
const RETRY_WANTED: Duration = Duration::from_secs(10);
const RETRY_QUEUE: Duration = Duration::from_secs(5 * 60);
/// Failed lookups in a row before the queue takes a break.
const MAX_FAILURES: u32 = 5;
const IDLE: Duration = Duration::from_secs(30);
/// Least time between two rounds of approving what the user no longer wants to see.
const AUTO_APPROVE_EVERY: Duration = Duration::from_secs(60);
/// How certain a match has to be to give a liked song its details.
const LIKED_MATCH_FROM: f64 = 0.9;
/// Between two searches on Spotify, and after one that failed.
const NEXT_ON_SPOTIFY: Duration = Duration::from_secs(10);
const REST_SPOTIFY: Duration = Duration::from_secs(30 * 60);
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
    /// Tracks approved unasked, so one that fails is not tried over and over.
    auto_approved: HashSet<i32>,
    /// No new match has come in since the last round of approving.
    auto_settled: bool,
    auto_ran_at: Option<Instant>,
    /// Nothing was looked up since the last round of keeping liked songs.
    likes_settled: bool,
    likes_ran_at: Option<Instant>,
    /// Tracks that Spotify gave an error for. The others don't wait for them.
    not_on_spotify: HashSet<i32>,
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

pub struct MatchLookup {
    executor: Arc<TaskExecutor>,
    state: Mutex<State>,
    wake: Notify,
}

impl MatchLookup {
    pub fn start(services: Arc<ServiceLayer>, executor: Arc<TaskExecutor>) -> Arc<Self> {
        let lookup = Arc::new(Self {
            executor,
            state: Mutex::default(),
            wake: Notify::new(),
        });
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

    /// Approve every match the user wants approved unasked, in a background task.
    /// Returns the task and its tracks, or `None` when there is nothing to do.
    /// `again` includes tracks that were tried before.
    pub fn auto_approve(
        &self,
        conn: &mut SqliteConnection,
        services: &ServiceLayer,
        again: bool,
    ) -> SoundomeResult<Option<(i32, Vec<i32>)>> {
        let Some(from) = services.match_service.auto_approve_from(conn)? else {
            return Ok(None);
        };
        let running = services
            .task_service
            .get_active(conn, TaskType::ApproveMatches)?;
        if !running.is_empty() {
            // What it leaves is picked up by the next round.
            self.state().auto_settled = false;
            return Ok(None);
        }
        let found = services
            .match_service
            .certain_matches(conn, Certain::From(from))?;
        let track_ids: Vec<i32> = {
            let mut state = self.state();
            state.auto_settled = true;
            state.auto_ran_at = Some(Instant::now());
            if again {
                state.auto_approved.clear();
            }
            found
                .into_iter()
                .filter_map(|(track, _)| track.id)
                .filter(|id| state.auto_approved.insert(*id))
                .collect()
        };
        if track_ids.is_empty() {
            return Ok(None);
        }
        let task = services
            .task_service
            .create_match_approval(conn, &track_ids, Some(from))?;
        let task_id = task.id.expect("created task must have an id");
        self.executor.enqueue(
            task_id,
            Work::ApproveMatches {
                track_ids: track_ids.clone(),
                from: Some(from),
            },
        );
        Ok(Some((task_id, track_ids)))
    }

    fn auto_approve_due(&self) -> bool {
        let state = self.state();
        !state.auto_settled
            && state
                .auto_ran_at
                .is_none_or(|at| at.elapsed() >= AUTO_APPROVE_EVERY)
    }

    /// Merge copies with the very same audio, once after every new track.
    async fn merge_identical(
        &self,
        conn: &mut SqliteConnection,
        services: &ServiceLayer,
        newest: &mut Option<i32>,
    ) -> SoundomeResult<()> {
        let latest = services.track_service.get_recent(conn, 1)?;
        let latest = latest.first().and_then(|t| t.id);
        if latest == *newest || tasks_active(conn, services)? {
            return Ok(());
        }
        *newest = latest;
        if identical_copies::merge(services, conn).await? > 0 {
            // What was a copy to choose from can be a liked song or a sure match now.
            let mut state = self.state();
            state.likes_settled = false;
            state.auto_settled = false;
        }
        Ok(())
    }

    fn likes_due(&self) -> bool {
        let state = self.state();
        !state.likes_settled
            && state
                .likes_ran_at
                .is_none_or(|at| at.elapsed() >= AUTO_APPROVE_EVERY)
    }

    /// Add what the user liked on Spotify or SoundCloud. They picked it already, so the
    /// match only decides on the details: those of a certain one, or else its own.
    async fn keep_likes(
        &self,
        conn: &mut SqliteConnection,
        services: &ServiceLayer,
    ) -> SoundomeResult<()> {
        if tasks_active(conn, services)? {
            return Ok(());
        }
        {
            let mut state = self.state();
            state.likes_settled = true;
            state.likes_ran_at = Some(Instant::now());
        }
        let liked = liked(conn, services)?;
        let mut kept = Vec::new();
        for track in services.match_service.looked_up(conn, &liked)? {
            let Some(id) = track.id.filter(|id| self.state().auto_approved.insert(*id)) else {
                continue;
            };
            let certain = Certain::From(LIKED_MATCH_FROM);
            let found = services.match_service.certain_match_of(conn, id, certain)?;
            match match_approval::add(services, conn, id, found.as_ref()).await {
                Ok(Some(track)) => kept.push(TaskTrackValidation {
                    track: track.display(),
                    track_id: None,
                    reason: None,
                }),
                Ok(None) => {}
                Err(e) => tracing::warn!("Could not keep liked song {id}: {e}"),
            }
        }
        if !kept.is_empty() {
            let label = match kept.len() {
                1 => "Added a liked track".to_string(),
                n => format!("Added {n} liked tracks"),
            };
            services.task_service.record_change(conn, label, kept);
        }
        Ok(())
    }

    /// Look on Spotify for a liked song that SoundCloud blocks, and have it downloaded in
    /// one of the next nights when it is there without doubt. Returns whether there was one.
    async fn queue_blocked(
        &self,
        conn: &mut SqliteConnection,
        services: &ServiceLayer,
    ) -> SoundomeResult<bool> {
        let mut liked = liked(conn, services)?;
        liked.retain(|id| !self.state().not_on_spotify.contains(id));
        let Some(track) = services.match_service.next_blocked(conn, &liked)? else {
            return Ok(false);
        };
        let found = match downloader::spotify::find(&track).await {
            Ok(found) => found,
            Err(e) => {
                self.state().not_on_spotify.extend(track.id);
                return Err(e);
            }
        };
        let same = found
            .into_iter()
            .find(|found| match_service::is_same_song(&track, found));
        let candidates: Vec<MatchCandidate> = same
            .iter()
            .map(|same| MatchCandidate {
                track: same.clone(),
                score: 1.0,
                provider: "spotify".to_string(),
            })
            .collect();
        if let (Some(id), Some(url)) = (
            track.id,
            same.and_then(|same| same.get_provider()?.external_url),
        ) {
            tracing::info!("{} is on Spotify: {url}", track.display());
            let owned = services.track_service.get_by_url(conn, &url);
            match owned.filter(|t| !t.needs_validation).and_then(|t| t.id) {
                Some(owned) => {
                    let _turn = CHANGING.lock().await;
                    match services.download_service.keep_copy(conn, owned, id).await {
                        Ok(_) => return Ok(true),
                        // It stays a card, and doesn't hold up the others.
                        Err(e) => tracing::warn!("Could not merge blocked track {id}: {e}"),
                    }
                }
                None => services.spotify_queue_service.add(
                    conn,
                    &QueuedSong {
                        id: None,
                        url,
                        title: track.display(),
                        rank: QueuedSong::NEW,
                        track_id: Some(id),
                        playlist_id: None,
                        position: None,
                        tries: 0,
                    },
                )?,
            }
        }
        services.match_service.save(conn, &track, &candidates)?;
        Ok(true)
    }

    /// Look on Spotify for the next track that is blocked or in review. Returns when to go
    /// on.
    async fn look_on_spotify(
        &self,
        conn: &mut SqliteConnection,
        services: &ServiceLayer,
    ) -> SoundomeResult<Duration> {
        if tasks_active(conn, services)? || !downloader::spotify::is_available() {
            return Ok(IDLE);
        }
        if self.queue_blocked(conn, services).await? {
            return Ok(NEXT_ON_SPOTIFY);
        }
        let skip = self.state().not_on_spotify.clone();
        let Some(track) = services.on_spotify_service.next(conn, &skip)? else {
            return Ok(RECHECK_LIST_FOR);
        };
        if let Err(e) = services.on_spotify_service.look(conn, &track).await {
            self.state().not_on_spotify.extend(track.id);
            return Err(e);
        }
        Ok(NEXT_ON_SPOTIFY)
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
        // The newest track when identical copies were last looked for.
        let mut newest = None;
        // When to look for the next track on Spotify, and the errors since the last one.
        let mut spotify_at: Option<Instant> = None;
        let mut spotify_errors = 0;
        loop {
            if self.auto_approve_due() {
                if let Err(e) = self.auto_approve(conn, services, false) {
                    tracing::warn!("Could not approve matches: {e}");
                }
            }
            match self.merge_identical(conn, services, &mut newest).await {
                Ok(()) => {}
                Err(e) => tracing::warn!("Could not merge identical copies: {e}"),
            }
            if self.likes_due() {
                if let Err(e) = self.keep_likes(conn, services).await {
                    tracing::warn!("Could not keep liked songs: {e}");
                }
            }
            if spotify_at.is_none_or(|at| Instant::now() >= at) {
                let pause = match self.look_on_spotify(conn, services).await {
                    Ok(pause) => {
                        spotify_errors = 0;
                        pause
                    }
                    Err(e) => {
                        tracing::warn!("Could not look for a track on Spotify: {e}");
                        spotify_errors += 1;
                        if spotify_errors < MAX_FAILURES {
                            NEXT_ON_SPOTIFY
                        } else {
                            REST_SPOTIFY
                        }
                    }
                };
                spotify_at = Some(Instant::now() + pause);
            }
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
                Ok(None) => {
                    let next = spotify_at.map(|at| at.saturating_duration_since(Instant::now()));
                    tokio::time::sleep(next.unwrap_or(IDLE).min(IDLE)).await;
                }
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
            state.auto_settled = false;
            state.likes_settled = false;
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

/// What the user liked on Spotify or SoundCloud, and didn't dislike here.
fn liked(conn: &mut SqliteConnection, services: &ServiceLayer) -> SoundomeResult<HashSet<i32>> {
    let mut liked = services.playlist_service.liked_track_ids(conn)?;
    for (id, rating) in services.track_service.get_ratings(conn)? {
        if rating == Rating::Disliked {
            liked.remove(&id);
        }
    }
    Ok(liked)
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
    database::init_connection(&Config::get().database.url)
}
