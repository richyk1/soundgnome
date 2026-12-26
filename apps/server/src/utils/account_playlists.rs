//! The playlists of the connected accounts, kept for a while: listing them takes
//! seconds, and the page asks again every few seconds while a sync runs.

use std::{
    future::Future,
    time::{Duration, Instant},
};

use shared::{models::AccountPlaylist, types::SoundomeResult};
use tokio::sync::Mutex;

const KEEP: Duration = Duration::from_secs(10 * 60);
/// A failure is remembered too, or every one of those requests would try again.
const KEEP_FAILURE: Duration = Duration::from_secs(60);

type Listed = Option<Vec<AccountPlaylist>>;

#[derive(Default)]
struct Account(Mutex<Option<(Instant, Listed)>>);

impl Account {
    /// `None` when the platform could not be read. Holds the lock while asking, so
    /// requests arriving together ask once.
    async fn get<F>(&self, refresh: bool, list: impl FnOnce() -> F) -> Listed
    where
        F: Future<Output = SoundomeResult<Vec<AccountPlaylist>>>,
    {
        let mut kept = self.0.lock().await;
        if let Some((at, listed)) = kept.as_ref() {
            let keep = if listed.is_some() { KEEP } else { KEEP_FAILURE };
            if !refresh && at.elapsed() < keep {
                return listed.clone();
            }
        }
        let listed = list()
            .await
            .inspect_err(|e| tracing::warn!("Could not list playlists: {e}"))
            .ok();
        *kept = Some((Instant::now(), listed.clone()));
        listed
    }
}

#[derive(Default)]
pub struct AccountPlaylists {
    spotify: Account,
    soundcloud: Account,
    youtube_music: Account,
}

impl AccountPlaylists {
    pub async fn spotify(&self, refresh: bool) -> Listed {
        self.spotify
            .get(refresh, fetcher::spotify::webapi::list_account_playlists)
            .await
    }

    pub async fn youtube_music(&self, refresh: bool) -> Listed {
        self.youtube_music
            .get(
                refresh,
                fetcher::youtube_music::YoutubeMusic::list_account_playlists,
            )
            .await
    }

    /// The account was connected or disconnected.
    pub async fn forget_youtube_music(&self) {
        *self.youtube_music.0.lock().await = None;
    }

    pub async fn soundcloud(&self, refresh: bool) -> Listed {
        self.soundcloud
            .get(refresh, || async {
                fetcher::soundcloud::Soundcloud::new()
                    .await?
                    .list_account_playlists()
                    .await
            })
            .await
    }
}
