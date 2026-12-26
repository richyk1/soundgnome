//! The YouTube Music account, connected with cookies copied from a browser.

use fetcher::youtube_music::auth;
use rocket::{delete, get, http::Status, post, serde::json::Json};
use rocket_okapi::openapi;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::utils::{
    account_playlists::AccountPlaylists,
    error::{CustomError, Error},
};

#[derive(Serialize, JsonSchema)]
pub struct YoutubeMusicStatus {
    pub connected: bool,
}

impl YoutubeMusicStatus {
    fn current() -> Json<Self> {
        Json(Self {
            connected: auth::is_connected(),
        })
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct ConnectBody {
    /// A cookies.txt file, a request copied as cURL, or a `Cookie` header.
    pub cookies: String,
}

fn error(status: Status, code: &str, message: String) -> Error {
    Error::Custom(CustomError {
        status,
        code: code.to_string(),
        message,
    })
}

/// Whether a YouTube Music account is connected.
#[openapi]
#[get("/providers/youtube-music")]
pub fn get_status() -> Json<YoutubeMusicStatus> {
    YoutubeMusicStatus::current()
}

/// Verify the copied login with YouTube and store it.
#[openapi]
#[post("/providers/youtube-music", data = "<body>")]
pub async fn connect(
    body: Json<ConnectBody>,
    accounts: &rocket::State<AccountPlaylists>,
) -> Result<Json<YoutubeMusicStatus>, Error> {
    let accepted = auth::connect(&body.cookies)
        .await
        .map_err(|e| error(Status::BadGateway, "Unreachable", e.to_string()))?;
    if !accepted {
        return Err(error(
            Status::BadRequest,
            "InvalidLogin",
            "YouTube doesn't accept this login. Copy it again while signed in.".to_string(),
        ));
    }
    accounts.forget_youtube_music().await;
    Ok(YoutubeMusicStatus::current())
}

/// Forget the stored login.
#[openapi]
#[delete("/providers/youtube-music")]
pub async fn disconnect(
    accounts: &rocket::State<AccountPlaylists>,
) -> Result<Json<YoutubeMusicStatus>, Error> {
    auth::disconnect()
        .map_err(|e| error(Status::InternalServerError, "Internal", e.to_string()))?;
    accounts.forget_youtube_music().await;
    Ok(YoutubeMusicStatus::current())
}
