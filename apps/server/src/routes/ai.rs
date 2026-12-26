//! AI connection settings.
//!
//! The API key only ever travels towards the server: responses carry its last
//! four characters. A saved key is reused only for the address it was entered
//! for, so changing the address cannot send it somewhere else.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use ai::{
    connection::{self, ModelInfo, Usage},
    settings::{AiSettings, Provider},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::RngCore;
use reqwest::Url;
use rocket::{delete, get, http::Status, patch, post, put, serde::json::Json};
use rocket_okapi::openapi;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use shared::http::HttpClientBuilder;

use crate::utils::error::{CustomError, Error};

fn failed(message: impl ToString) -> Error {
    Error::Custom(CustomError {
        status: Status::BadRequest,
        code: "AiSettingsFailed".to_string(),
        message: message.to_string(),
    })
}

fn explain(error: shared::errors::Error) -> Error {
    failed(ai::error_message(&error))
}

// ── Status ────────────────────────────────────────────────────────────────────

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AiSource {
    /// Set up on the AI page.
    App,
    /// Taken from the server configuration (`[ai]`, `SOUNDOME__AI__*`).
    Server,
    None,
}

#[derive(Serialize, JsonSchema)]
pub struct AiStatus {
    pub source: AiSource,
    pub enabled: bool,
    pub provider: Option<Provider>,
    pub base_url: Option<String>,
    pub model: Option<String>,
    /// Model used with OpenRouter when none is chosen.
    pub default_model: &'static str,
    pub has_key: bool,
    /// Last characters of the saved key, unless it is too short to show any.
    pub key_hint: Option<String>,
    pub clean_soundcloud: bool,
    pub clean_unmatched: bool,
    /// Removing the connection made here would bring server settings back.
    pub has_server_config: bool,
    /// Why automatic cleanup last failed, if it hasn't worked since.
    pub last_error: Option<String>,
}

fn key_hint(key: &str) -> Option<String> {
    let chars: Vec<char> = key.chars().collect();
    // A short key's tail would give away too much of it.
    (chars.len() >= 16).then(|| chars[chars.len() - 4..].iter().collect())
}

impl AiStatus {
    fn current() -> Self {
        let server = AiSettings::from_server_config(&config::Config::get().ai);
        let has_server_config = server.is_some();
        let (source, settings) = match (AiSettings::stored(), server) {
            (Some(s), _) => (AiSource::App, Some(s)),
            (None, Some(s)) => (AiSource::Server, Some(s)),
            (None, None) => (AiSource::None, None),
        };
        Self {
            source,
            enabled: settings.as_ref().is_some_and(|s| s.enabled),
            provider: settings.as_ref().map(|s| s.provider),
            base_url: settings.as_ref().and_then(|s| s.base_url.clone()),
            model: settings.as_ref().and_then(|s| s.model.clone()),
            default_model: ai::DEFAULT_MODEL,
            has_key: settings.as_ref().is_some_and(|s| s.api_key.is_some()),
            key_hint: settings
                .as_ref()
                .and_then(|s| s.api_key.as_deref())
                .and_then(key_hint),
            clean_soundcloud: settings.as_ref().is_none_or(|s| s.clean_soundcloud),
            clean_unmatched: settings.as_ref().is_none_or(|s| s.clean_unmatched),
            has_server_config,
            last_error: ai::last_error(),
        }
    }
}

/// Current AI connection and options.
#[openapi]
#[get("/ai")]
pub fn get_status() -> Json<AiStatus> {
    Json(AiStatus::current())
}

// ── Connection ────────────────────────────────────────────────────────────────

#[derive(Deserialize, JsonSchema)]
pub struct AiConnection {
    pub provider: Provider,
    /// Leave out to keep the saved key.
    pub api_key: Option<String>,
    pub base_url: Option<String>,
    pub model: Option<String>,
}

fn filled(value: Option<String>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl AiConnection {
    /// Combine the submitted connection with the options and key in effect.
    fn resolve(self, current: Option<AiSettings>) -> AiSettings {
        let mut settings = AiSettings {
            provider: self.provider,
            api_key: filled(self.api_key),
            base_url: filled(self.base_url).filter(|_| self.provider != Provider::OpenRouter),
            model: filled(self.model),
            ..AiSettings::new(self.provider)
        };
        if let Some(current) = current {
            settings.clean_soundcloud = current.clean_soundcloud;
            settings.clean_unmatched = current.clean_unmatched;
            let same_server = settings.provider == current.provider
                && matches!((settings.url(), current.url()), (Ok(a), Ok(b)) if a == b);
            if settings.api_key.is_none() && same_server {
                settings.api_key = current.api_key;
            }
        }
        settings
    }
}

/// Test a connection and, if it works, save it and turn AI on.
#[openapi]
#[put("/ai", data = "<body>")]
pub async fn save_connection(body: Json<AiConnection>) -> Result<Json<AiStatus>, Error> {
    let settings = body.into_inner().resolve(AiSettings::current());
    connection::test(&settings).await.map_err(explain)?;
    settings.store().map_err(failed)?;
    ai::record_success();
    Ok(Json(AiStatus::current()))
}

#[derive(Deserialize, JsonSchema)]
pub struct AiOptions {
    pub enabled: Option<bool>,
    pub clean_soundcloud: Option<bool>,
    pub clean_unmatched: Option<bool>,
}

/// Turn AI, or one of its automatic uses, on or off.
#[openapi]
#[patch("/ai", data = "<body>")]
pub fn update_options(body: Json<AiOptions>) -> Result<Json<AiStatus>, Error> {
    let mut settings =
        AiSettings::current().ok_or_else(|| failed("Connect an AI provider first."))?;
    settings.enabled = body.enabled.unwrap_or(settings.enabled);
    settings.clean_soundcloud = body.clean_soundcloud.unwrap_or(settings.clean_soundcloud);
    settings.clean_unmatched = body.clean_unmatched.unwrap_or(settings.clean_unmatched);
    settings.store().map_err(failed)?;
    Ok(Json(AiStatus::current()))
}

/// Forget the connection made here, key included.
#[openapi]
#[delete("/ai")]
pub fn remove_connection() -> Result<Json<AiStatus>, Error> {
    AiSettings::clear().map_err(failed)?;
    ai::record_success();
    Ok(Json(AiStatus::current()))
}

/// Models a connection offers. Works before the connection is saved.
#[openapi]
#[post("/ai/models", data = "<body>")]
pub async fn list_models(body: Json<AiConnection>) -> Result<Json<Vec<ModelInfo>>, Error> {
    let settings = body.into_inner().resolve(AiSettings::current());
    connection::models(&settings)
        .await
        .map(Json)
        .map_err(explain)
}

/// Spend on the connected OpenRouter key; `null` for other providers.
#[openapi]
#[get("/ai/usage")]
pub async fn get_usage() -> Result<Json<Option<Usage>>, Error> {
    match AiSettings::current() {
        Some(s) if s.provider == Provider::OpenRouter && s.api_key.is_some() => {
            connection::usage(&s).await.map(Some).map(Json)
        }
        _ => Ok(Json(None)),
    }
    .map_err(explain)
}

// ── OpenRouter sign-in (OAuth PKCE) ───────────────────────────────────────────

struct PendingLogin {
    state: String,
    verifier: String,
    started: Instant,
}

/// One login at a time is enough for a single-user app; a new one replaces it.
static PENDING: Mutex<Option<PendingLogin>> = Mutex::new(None);

/// OpenRouter's authorization codes expire after ten minutes.
const LOGIN_WINDOW: Duration = Duration::from_secs(15 * 60);

fn random_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

#[derive(Deserialize, JsonSchema)]
pub struct OpenRouterStart {
    /// Page to return to, on this app's own address. Leave out to have OpenRouter
    /// show a code instead, for addresses it can't return to.
    pub callback_url: Option<String>,
    /// Name OpenRouter gives the key.
    pub label: String,
}

#[derive(Serialize, JsonSchema)]
pub struct OpenRouterLogin {
    pub url: String,
    /// Send back with the code to finish.
    pub state: String,
}

/// Begin the OpenRouter login and return the page where the user approves it.
#[openapi]
#[post("/ai/openrouter/start", data = "<body>")]
pub fn start_openrouter(body: Json<OpenRouterStart>) -> Result<Json<OpenRouterLogin>, Error> {
    let state = random_token();
    let verifier = random_token();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut url = Url::parse_with_params(
        "https://openrouter.ai/auth",
        [
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
            ("key_label", body.label.as_str()),
            // Only prefilled: the user can change or clear it before approving.
            ("limit", "5"),
        ],
    )
    .map_err(failed)?;
    if let Some(callback_url) = &body.callback_url {
        url.query_pairs_mut()
            .append_pair("callback_url", callback_url)
            .append_pair("state", &state);
    }

    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(PendingLogin {
        state: state.clone(),
        verifier,
        started: Instant::now(),
    });
    Ok(Json(OpenRouterLogin {
        url: url.into(),
        state,
    }))
}

#[derive(Deserialize, JsonSchema)]
pub struct OpenRouterFinish {
    pub code: String,
    pub state: String,
}

#[derive(Serialize, JsonSchema)]
pub struct OpenRouterResult {
    pub status: AiStatus,
    /// The key was saved, but the test request failed.
    pub warning: Option<String>,
}

/// Exchange the approved login for an API key and save it.
#[openapi]
#[post("/ai/openrouter/finish", data = "<body>")]
pub async fn finish_openrouter(
    body: Json<OpenRouterFinish>,
) -> Result<Json<OpenRouterResult>, Error> {
    #[derive(Deserialize)]
    struct Exchanged {
        key: String,
    }

    let pending = PENDING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take_if(|p| p.state == body.state)
        .filter(|p| p.started.elapsed() < LOGIN_WINDOW)
        .ok_or_else(|| failed("This OpenRouter login has expired. Please connect again."))?;

    let response = HttpClientBuilder::get_reqwest_client()
        .map_err(explain)?
        .post(format!("{}auth/keys", ai::settings::OPENROUTER_URL))
        .timeout(Duration::from_secs(20))
        .json(&serde_json::json!({
            "code": body.code,
            "code_verifier": pending.verifier,
            "code_challenge_method": "S256",
        }))
        .send()
        .await
        .map_err(|_| failed("OpenRouter didn't respond. Please connect again."))?;
    if !response.status().is_success() {
        return Err(failed(format!(
            "OpenRouter refused the login ({}). Please connect again.",
            response.status()
        )));
    }
    let exchanged: Exchanged = response
        .json()
        .await
        .map_err(|_| failed("OpenRouter sent an unexpected answer. Please connect again."))?;

    let current = AiSettings::current();
    let model = current
        .as_ref()
        .filter(|c| c.provider == Provider::OpenRouter)
        .and_then(|c| c.model.clone());
    let settings = AiConnection {
        provider: Provider::OpenRouter,
        api_key: Some(exchanged.key),
        base_url: None,
        model,
    }
    .resolve(current);

    // Save before testing: the code is spent, so the key could not be fetched again.
    settings.store().map_err(failed)?;
    ai::record_success();
    let warning = connection::test(&settings).await.err().map(|e| match e {
        shared::errors::Error::Config(m) | shared::errors::Error::Network(m) => m,
        other => other.to_string(),
    });
    Ok(Json(OpenRouterResult {
        status: AiStatus::current(),
        warning,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved() -> AiSettings {
        AiSettings {
            api_key: Some("sk-saved-key-000000".into()),
            base_url: Some("https://llm.example.com/v1".into()),
            clean_unmatched: false,
            ..AiSettings::new(Provider::Custom)
        }
    }

    fn submit(provider: Provider, base_url: &str) -> AiConnection {
        AiConnection {
            provider,
            api_key: Some("  ".into()),
            base_url: Some(base_url.into()),
            model: Some("m".into()),
        }
    }

    #[test]
    fn a_saved_key_is_kept_for_the_same_address_only() {
        let same = submit(Provider::Custom, "https://llm.example.com/v1/").resolve(Some(saved()));
        assert_eq!(same.api_key, saved().api_key);
        assert!(!same.clean_unmatched, "options survive a new connection");

        for (provider, url) in [
            (Provider::Custom, "https://evil.example/v1"),
            (Provider::Custom, "https://llm.example.com/other"),
            (Provider::OpenRouter, ""),
            (Provider::Ollama, "https://llm.example.com/v1"),
        ] {
            let other = submit(provider, url).resolve(Some(saved()));
            assert_eq!(other.api_key, None, "{provider:?} {url}");
        }
    }

    #[test]
    fn the_hint_never_reveals_a_short_key() {
        assert_eq!(key_hint("sk-or-v1-0123456789abcd").as_deref(), Some("abcd"));
        assert_eq!(key_hint("short-key"), None);
    }
}
