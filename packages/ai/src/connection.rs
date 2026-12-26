//! Checks and lookups against the AI server a connection points at.

use std::time::Duration;

use reqwest::{RequestBuilder, StatusCode};
use serde::{Deserialize, Serialize};
use shared::{
    errors::Error, http::HttpClientBuilder, models::SimplifiedTrack, types::SoundomeResult,
};
use tokio::{net::TcpStream, time::timeout};

use crate::{
    error_message, prompts,
    settings::{AiSettings, Provider},
    AIBackend, AIClient,
};

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct ModelInfo {
    pub id: String,
    /// Display name, when it differs from the id.
    pub name: Option<String>,
    /// When the provider added it, in Unix seconds.
    pub created: Option<i64>,
    /// US dollars per million input tokens, when the provider publishes it.
    pub input_price: Option<f64>,
    pub output_price: Option<f64>,
}

/// Spend on an OpenRouter key, in US dollars.
#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Usage {
    #[serde(default)]
    pub usage_monthly: f64,
    /// `None` when the key has no spending limit.
    pub limit_remaining: Option<f64>,
}

fn problem(message: impl Into<String>) -> Error {
    Error::Config(message.into())
}

/// Whether the server accepts connections. An unreachable server would
/// otherwise hold every request for its full timeout.
pub(crate) async fn check_reachable(settings: &AiSettings) -> SoundomeResult<()> {
    let url = settings.url()?;
    let host = url.host_str().unwrap_or_default();
    let port = url.port_or_known_default().unwrap_or(443);
    match timeout(
        Duration::from_secs(5),
        TcpStream::connect((host.trim_matches(['[', ']']), port)),
    )
    .await
    {
        Ok(Ok(_)) => Ok(()),
        _ => Err(Error::Network(format!(
            "{host} isn't answering. Check the address, and that the server is running."
        ))),
    }
}

fn get(settings: &AiSettings, path: &str) -> SoundomeResult<RequestBuilder> {
    let url = settings
        .url()?
        .join(path)
        .map_err(|e| problem(e.to_string()))?;
    let request = HttpClientBuilder::get_reqwest_client()?
        .get(url)
        .timeout(Duration::from_secs(20));
    Ok(match &settings.api_key {
        Some(key) => request.bearer_auth(key),
        None => request,
    })
}

async fn get_json<T: serde::de::DeserializeOwned>(
    settings: &AiSettings,
    path: &str,
) -> SoundomeResult<T> {
    let response = get(settings, path)?.send().await.map_err(|e| {
        Error::Network(format!("The AI server didn't respond: {}", e.without_url()))
    })?;
    match response.status() {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            Err(problem("The API key was rejected."))
        }
        status if !status.is_success() => Err(Error::Network(format!(
            "The AI server answered with an error ({status})."
        ))),
        _ => response
            .json()
            .await
            .map_err(|_| Error::Network("The AI server sent an unexpected answer.".to_string())),
    }
}

/// Verify a connection by cleaning a sample title, so a success means the
/// address, key, and model all work for what the app asks of them.
pub async fn test(settings: &AiSettings) -> SoundomeResult<()> {
    match settings.provider {
        Provider::OpenRouter if settings.api_key.is_none() => {
            return Err(problem("Enter an API key."))
        }
        Provider::Custom | Provider::Ollama if settings.model.is_none() => {
            return Err(problem("Choose a model."))
        }
        _ => {}
    }

    check_reachable(settings).await?;

    // OpenRouter's model list is public, so only this shows a bad key as such.
    // Elsewhere the request below reports it: not every server lists models.
    if settings.provider == Provider::OpenRouter {
        get_json::<serde_json::Value>(settings, "key").await?;
    }

    let sample = SimplifiedTrack {
        id: "test".to_string(),
        title: "Daft Punk - One More Time (Official Video) [FREE DL]".to_string(),
        artists: vec!["Daft Punk".to_string()],
    };
    let client = AIClient::from_settings(settings)?;
    let prompt = prompts::clean_track_title_and_artist_name(true)?;
    match timeout(
        Duration::from_secs(60),
        client.generate_with_data(&prompt, sample),
    )
    .await
    {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(e)) => {
            let message = error_message(&e);
            Err(problem(if message == "The API key was rejected." {
                message
            } else {
                format!("The connection works, but the model didn't: {message}")
            }))
        }
        Err(_) => Err(problem(
            "The model took longer than a minute to answer. Try a faster one.",
        )),
    }
}

/// Models the connection offers, newest first, limited to those that can return the
/// structured answers cleanup needs where the provider says so.
pub async fn models(settings: &AiSettings) -> SoundomeResult<Vec<ModelInfo>> {
    #[derive(Deserialize)]
    struct List {
        data: Vec<Model>,
    }
    #[derive(Deserialize)]
    struct Model {
        id: String,
        name: Option<String>,
        created: Option<i64>,
        #[serde(default)]
        supported_parameters: Vec<String>,
        pricing: Option<Pricing>,
    }
    #[derive(Deserialize)]
    struct Pricing {
        prompt: Option<String>,
        completion: Option<String>,
    }
    #[derive(Deserialize)]
    struct OllamaList {
        models: Vec<OllamaModel>,
    }
    #[derive(Deserialize)]
    struct OllamaModel {
        name: String,
    }

    check_reachable(settings).await?;

    let mut models: Vec<ModelInfo> = if settings.provider == Provider::Ollama {
        get_json::<OllamaList>(settings, "api/tags")
            .await?
            .models
            .into_iter()
            .map(|m| ModelInfo {
                id: m.name,
                name: None,
                created: None,
                input_price: None,
                output_price: None,
            })
            .collect()
    } else {
        let official = settings.provider == Provider::OpenRouter;
        let per_million = |price: Option<&String>| -> Option<f64> {
            // Routers, whose price depends on the model they pick, report -1.
            let price = price?.parse::<f64>().ok().filter(|p| *p >= 0.0)?;
            Some(price * 1_000_000.0)
        };
        get_json::<List>(settings, "models")
            .await?
            .data
            .into_iter()
            .filter(|m| {
                !official
                    || (m.supported_parameters.iter().any(|p| p == "structured_outputs")
                        // Batch variants answer hours later.
                        && !m.id.ends_with(":batch"))
            })
            .map(|m| ModelInfo {
                input_price: per_million(m.pricing.as_ref().and_then(|p| p.prompt.as_ref())),
                output_price: per_million(m.pricing.as_ref().and_then(|p| p.completion.as_ref())),
                name: m.name.filter(|name| *name != m.id),
                created: m.created,
                id: m.id,
            })
            .collect()
    };
    models.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| a.id.cmp(&b.id)));
    Ok(models)
}

/// Spend on the connected OpenRouter key.
pub async fn usage(settings: &AiSettings) -> SoundomeResult<Usage> {
    #[derive(Deserialize)]
    struct Key {
        data: Usage,
    }
    Ok(get_json::<Key>(settings, "key").await?.data)
}
