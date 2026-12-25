//! Any server speaking the OpenAI chat completions API.
//!
//! Separate from the OpenRouter backend because its client library only accepts
//! OpenRouter-style keys, which rules out keyless servers and other providers.

use std::time::Duration;

use async_trait::async_trait;
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use shared::{errors::Error, http::HttpClientBuilder, types::SoundomeResult};

use super::StructuredRequest;
use crate::AIBackend;

pub struct CompatibleAI {
    endpoint: Url,
    api_key: Option<String>,
    model: String,
}

impl CompatibleAI {
    const TIMEOUT: Duration = Duration::from_secs(180);

    /// `base` is the address right before `/chat/completions`, ending in `/`.
    pub fn new(base: &Url, api_key: Option<String>, model: String) -> SoundomeResult<Self> {
        Ok(Self {
            endpoint: base
                .join("chat/completions")
                .map_err(|e| Error::Config(e.to_string()))?,
            api_key,
            model,
        })
    }

    async fn complete(&self, prompt: &str, schema: Option<&Value>) -> SoundomeResult<String> {
        let mut body = json!({
            "model": self.model,
            "messages": [{ "role": "user", "content": prompt }],
        });
        if let Some(schema) = schema {
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": { "name": "tracks", "strict": true, "schema": schema },
            });
        }

        let mut request = HttpClientBuilder::get_reqwest_client()?
            .post(self.endpoint.clone())
            .timeout(Self::TIMEOUT)
            .json(&body);
        if let Some(key) = &self.api_key {
            request = request.bearer_auth(key);
        }
        let response = request.send().await.map_err(|e| {
            Error::Network(format!("The AI server didn't respond: {}", e.without_url()))
        })?;

        let status = response.status();
        if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
            return Err(Error::Network("The API key was rejected.".to_string()));
        }
        let answer: Value = response.json().await.unwrap_or_default();
        if !status.is_success() {
            let reason = answer["error"]["message"].as_str().unwrap_or("no details");
            return Err(Error::Network(format!(
                "The AI server answered with an error ({status}): {reason}"
            )));
        }
        answer["choices"][0]["message"]["content"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| Error::Network("The AI server sent an empty answer.".to_string()))
    }
}

#[async_trait]
impl AIBackend for CompatibleAI {
    async fn generate(&self, prompt: &str) -> SoundomeResult<String> {
        self.complete(prompt, None).await
    }

    async fn generate_with_data<
        T: schemars::JsonSchema + for<'de> Deserialize<'de> + Serialize + Send,
    >(
        &self,
        prompt: &str,
        data: T,
    ) -> SoundomeResult<T> {
        let request = StructuredRequest::new(prompt, &data)?;
        let answer = self
            .complete(&request.prompt, Some(&request.schema))
            .await?;
        request.parse(serde_json::from_str(&answer).map_err(Error::Json)?)
    }
}
