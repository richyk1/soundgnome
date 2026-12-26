pub mod backends;
pub mod connection;
pub mod prompts;
pub mod settings;

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use backends::{compatible::CompatibleAI, ollama::OllamaAI, openrouter::OpenRouterAI};
use config::{models::AiConfig, Config};
use serde::{Deserialize, Serialize};
use settings::{AiSettings, Provider};
use shared::{errors::Error, models::SimplifiedTrack, types::SoundomeResult};

/// Model used with OpenRouter when none is chosen: cheap, and it supports the
/// structured answers cleanup relies on. OpenRouter keeps this name pointed at
/// the newest DeepSeek Flash.
pub const DEFAULT_MODEL: &str = "~deepseek/deepseek-flash-latest";

#[async_trait]
pub trait AIBackend {
    async fn generate(&self, prompt: &str) -> SoundomeResult<String>;
    async fn generate_with_data<
        T: schemars::JsonSchema + for<'de> Deserialize<'de> + Serialize + Send,
    >(
        &self,
        prompt: &str,
        data: T,
    ) -> SoundomeResult<T>;
}

#[allow(clippy::large_enum_variant)]
pub enum AIBackendInstance {
    OpenRouter(OpenRouterAI),
    Compatible(CompatibleAI),
    Ollama(OllamaAI),
    /// Tries each backend in order. The first successful response is returned.
    Fallback(Vec<AIBackendInstance>),
}

#[async_trait]
impl AIBackend for AIBackendInstance {
    async fn generate(&self, prompt: &str) -> SoundomeResult<String> {
        match self {
            AIBackendInstance::OpenRouter(b) => b.generate(prompt).await,
            AIBackendInstance::Compatible(b) => b.generate(prompt).await,
            AIBackendInstance::Ollama(b) => b.generate(prompt).await,
            AIBackendInstance::Fallback(backends) => {
                let mut last_err = Error::NoAIBackend;
                for backend in backends {
                    match backend.generate(prompt).await {
                        Ok(result) => return Ok(result),
                        Err(err) => {
                            tracing::warn!(
                                "AI backend failed, trying next in fallback chain: {}",
                                err
                            );
                            last_err = err;
                        }
                    }
                }
                Err(last_err)
            }
        }
    }

    async fn generate_with_data<
        T: schemars::JsonSchema + for<'de> Deserialize<'de> + Serialize + Send,
    >(
        &self,
        prompt: &str,
        data: T,
    ) -> SoundomeResult<T> {
        match self {
            AIBackendInstance::OpenRouter(b) => b.generate_with_data(prompt, data).await,
            AIBackendInstance::Compatible(b) => b.generate_with_data(prompt, data).await,
            AIBackendInstance::Ollama(b) => b.generate_with_data(prompt, data).await,
            AIBackendInstance::Fallback(backends) => {
                if backends.is_empty() {
                    return Err(Error::NoAIBackend);
                }

                // Pre-serialize data before it may be consumed by the first backend,
                // so that remaining backends can still receive a prompt with the data.
                let pre_built_prompt = crate::prompts::prompt_with_data(prompt, &data)?;

                let mut backends_iter = backends.iter();

                // First backend: use generate_with_data for proper structured output.
                if let Some(first) = backends_iter.next() {
                    match first.generate_with_data(prompt, data).await {
                        Ok(result) => return Ok(result),
                        Err(err) => {
                            tracing::warn!(
                                "Primary AI backend failed for structured generation, \
                                 trying fallback(s) with plain JSON mode: {}",
                                err
                            );
                            // data is consumed; fall back to plain generate for remaining backends.
                            let mut last_err = err;
                            for backend in backends_iter {
                                match backend.generate(&pre_built_prompt).await {
                                    Ok(text) => {
                                        return serde_json::from_str::<T>(&text)
                                            .map_err(Error::Json);
                                    }
                                    Err(e) => {
                                        tracing::warn!("Fallback AI backend also failed: {}", e);
                                        last_err = e;
                                    }
                                }
                            }
                            return Err(last_err);
                        }
                    }
                }

                Err(Error::NoAIBackend)
            }
        }
    }
}

pub struct AIClient;

impl AIClient {
    /// Client for the connection in effect (see [`AiSettings`]).
    #[allow(clippy::new_ret_no_self)]
    pub fn new() -> SoundomeResult<AIBackendInstance> {
        match AiSettings::stored() {
            Some(settings) => Self::from_settings(&settings),
            None => Self::from_config(&Config::get().ai),
        }
    }

    pub fn from_settings(settings: &AiSettings) -> SoundomeResult<AIBackendInstance> {
        if settings.enabled && settings.provider != Provider::Ollama {
            let official = settings.provider == Provider::OpenRouter;
            let fallback = if official { DEFAULT_MODEL } else { "" };
            let mut backend = CompatibleAI::new(
                &settings.url()?,
                settings.api_key.clone(),
                settings.model.clone().unwrap_or(fallback.to_string()),
            )?;
            if official {
                backend = backend.with_openrouter_options();
            }
            return Ok(AIBackendInstance::Compatible(backend));
        }
        Self::from_config(&settings.to_config()?)
    }

    pub fn from_config(ai_config: &AiConfig) -> SoundomeResult<AIBackendInstance> {
        if !ai_config.enabled {
            return Err(Error::Config("AI is not enabled".to_string()));
        }

        let mut backends: Vec<AIBackendInstance> = Vec::new();

        for provider_name in &ai_config.provider_order {
            match provider_name.as_str() {
                "ollama" => match &ai_config.ollama {
                    Some(cfg) => match OllamaAI::new(cfg) {
                        Ok(ollama) => backends.push(AIBackendInstance::Ollama(ollama)),
                        Err(err) => {
                            tracing::warn!("Failed to configure Ollama backend: {}", err)
                        }
                    },
                    None => tracing::warn!(
                        "'ollama' is listed in ai.provider_order but [ai.ollama] is not configured"
                    ),
                },
                "openrouter" => match &ai_config.openrouter {
                    Some(cfg) => match OpenRouterAI::new(cfg) {
                        Ok(openrouter) => {
                            backends.push(AIBackendInstance::OpenRouter(openrouter))
                        }
                        Err(err) => {
                            tracing::warn!("Failed to configure OpenRouter backend: {}", err)
                        }
                    },
                    None => tracing::warn!(
                        "'openrouter' is listed in ai.provider_order but [ai.openrouter] is not configured"
                    ),
                },
                unknown => {
                    tracing::warn!(
                        "Unknown AI provider '{}' in ai.provider_order, skipping",
                        unknown
                    );
                }
            }
        }

        if backends.is_empty() {
            return Err(Error::NoAIBackend);
        }

        if backends.len() == 1 {
            return Ok(backends.remove(0));
        }

        Ok(AIBackendInstance::Fallback(backends))
    }
}

/// Automatic uses of AI, each of which can be switched off.
#[derive(Debug, Clone, Copy)]
pub enum Cleanup {
    SoundCloud,
    Unmatched,
}

/// Recent failures of automatic cleanup.
#[derive(Default)]
struct Health {
    consecutive_failures: u32,
    paused_until: Option<Instant>,
    last_error: Option<String>,
}

static HEALTH: Mutex<Option<Health>> = Mutex::new(None);

/// Failures in a row before automatic cleanup pauses.
const MAX_FAILURES: u32 = 2;
const PAUSE: Duration = Duration::from_secs(5 * 60);

fn with_health<R>(f: impl FnOnce(&mut Health) -> R) -> R {
    let mut health = HEALTH.lock().unwrap_or_else(|e| e.into_inner());
    f(health.get_or_insert_with(Health::default))
}

/// Client for unattended cleanup. Errors when the user turned this use off, or
/// while the AI server is unavailable, so imports never wait on an outage.
pub async fn automatic_client(cleanup: Cleanup) -> SoundomeResult<AIBackendInstance> {
    let client = AIClient::new()?;
    let stored = AiSettings::stored();
    if let Some(settings) = &stored {
        let wanted = match cleanup {
            Cleanup::SoundCloud => settings.clean_soundcloud,
            Cleanup::Unmatched => settings.clean_unmatched,
        };
        if !wanted {
            return Err(Error::Config(format!("{cleanup:?} cleanup is turned off")));
        }
    }

    if with_health(|h| h.paused_until.is_some_and(|until| Instant::now() < until)) {
        return Err(Error::Network(
            "AI cleanup is paused after repeated failures".to_string(),
        ));
    }

    // With several providers configured, a dead first one is what the
    // fallback chain is for.
    if !matches!(client, AIBackendInstance::Fallback(_)) {
        if let Some(settings) = stored.or_else(|| AiSettings::from_server_config(&Config::get().ai))
        {
            if let Err(e) = connection::check_reachable(&settings).await {
                with_health(|h| {
                    h.last_error = Some(error_message(&e));
                    h.paused_until = Some(Instant::now() + PAUSE);
                });
                return Err(e);
            }
        }
    }
    Ok(client)
}

/// Record a failed automatic request. Returns `true` once cleanup should stop.
pub fn record_failure(error: &Error) -> bool {
    with_health(|h| {
        h.consecutive_failures += 1;
        h.last_error = Some(error_message(error));
        let stop = h.consecutive_failures >= MAX_FAILURES;
        if stop {
            h.consecutive_failures = 0;
            h.paused_until = Some(Instant::now() + PAUSE);
        }
        stop
    })
}

/// Forget earlier failures, after a success or a change of connection.
pub fn record_success() {
    with_health(|h| *h = Health::default());
}

/// Why automatic cleanup last failed, if it hasn't worked since.
pub fn last_error() -> Option<String> {
    with_health(|h| h.last_error.clone())
}

/// Error text for the user. Connection problems already read as sentences, so
/// they go without the "network error:" style prefix.
pub fn error_message(error: &Error) -> String {
    match error {
        Error::Config(message) | Error::Network(message) => message.clone(),
        other => other.to_string(),
    }
}

/// Clean and standardize one track's title and artist names via the configured
/// AI backend, returning the result as a suggestion for review (nothing is persisted).
pub async fn clean_track_metadata(track: SimplifiedTrack) -> SoundomeResult<SimplifiedTrack> {
    let client = AIClient::new()?;
    let prompt = prompts::clean_track_title_and_artist_name(true)?;
    client.generate_with_data(&prompt, track).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_after_repeated_failures_and_recovers() {
        let error = Error::Network("down".to_string());
        assert!(
            !record_failure(&error),
            "one bad answer must not stop a run"
        );
        assert!(record_failure(&error));
        assert!(with_health(|h| h.paused_until.is_some()));
        assert_eq!(last_error().as_deref(), Some("down"));

        record_success();
        assert!(with_health(|h| h.paused_until.is_none()));
        assert!(last_error().is_none());
        assert!(!record_failure(&error), "the count starts over");
        record_success();
    }
}
