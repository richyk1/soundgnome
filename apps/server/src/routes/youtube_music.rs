//! The YouTube Music account, connected with a code approved at Google.

use fetcher::youtube_music::auth;
use rocket::{delete, get, http::Status, post, serde::json::Json};
use rocket_okapi::openapi;
use schemars::JsonSchema;
use serde::Serialize;

use crate::utils::{
    account_playlists::AccountPlaylists,
    error::{CustomError, Error},
};

#[derive(Serialize, JsonSchema)]
pub struct YoutubeMusicStatus {
    pub connected: bool,
    /// A code waiting to be approved. Gone once it was, or has expired.
    pub login: Option<YoutubeMusicCode>,
}

#[derive(Serialize, JsonSchema)]
pub struct YoutubeMusicCode {
    pub code: String,
    /// Where to enter it.
    pub url: String,
}

impl YoutubeMusicStatus {
    fn current() -> Json<Self> {
        Json(Self {
            connected: auth::is_connected(),
            login: auth::pending().map(|c| YoutubeMusicCode {
                code: c.code,
                url: c.url,
            }),
        })
    }
}

/// Whether a YouTube Music account is connected, or about to be.
#[openapi]
#[get("/providers/youtube-music")]
pub fn get_status() -> Json<YoutubeMusicStatus> {
    YoutubeMusicStatus::current()
}

/// Start connecting: get a code to approve. Poll the status until it is.
#[openapi]
#[post("/providers/youtube-music/login")]
pub async fn begin_login(
    accounts: &rocket::State<AccountPlaylists>,
) -> Result<Json<YoutubeMusicStatus>, Error> {
    accounts.forget_youtube_music().await;
    auth::begin_login().await.map_err(|e| {
        Error::Custom(CustomError {
            status: Status::BadGateway,
            code: "Unreachable".to_string(),
            message: e.to_string(),
        })
    })?;
    Ok(YoutubeMusicStatus::current())
}

/// Stop waiting for the code to be approved.
#[openapi]
#[delete("/providers/youtube-music/login")]
pub fn cancel_login() -> Json<YoutubeMusicStatus> {
    auth::cancel_login();
    YoutubeMusicStatus::current()
}

/// Forget the login.
#[openapi]
#[delete("/providers/youtube-music")]
pub async fn disconnect(
    accounts: &rocket::State<AccountPlaylists>,
) -> Result<Json<YoutubeMusicStatus>, Error> {
    auth::disconnect().await.map_err(|e| {
        Error::Custom(CustomError {
            status: Status::InternalServerError,
            code: "Internal".to_string(),
            message: e.to_string(),
        })
    })?;
    accounts.forget_youtube_music().await;
    Ok(YoutubeMusicStatus::current())
}
