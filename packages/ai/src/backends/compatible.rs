//! Any server speaking the OpenAI chat completions API.
//!
//! Separate from the OpenRouter backend because its client library only accepts
//! OpenRouter-style keys, which rules out keyless servers and other providers,
//! and cannot turn reasoning off.

use std::time::Duration;

use async_trait::async_trait;
use reqwest::{Response, StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use shared::{errors::Error, http::HttpClientBuilder, types::SoundomeResult};

use super::StructuredRequest;
use crate::AIBackend;

pub struct CompatibleAI {
    endpoint: Url,
    api_key: Option<String>,
    model: String,
    openrouter: bool,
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
            openrouter: false,
        })
    }

    /// Send OpenRouter's own request options along.
    pub fn with_openrouter_options(mut self) -> Self {
        self.openrouter = true;
        self
    }

    async fn send(&self, body: &Value) -> SoundomeResult<Response> {
        let mut request = HttpClientBuilder::get_reqwest_client()?
            .post(self.endpoint.clone())
            .timeout(Self::TIMEOUT)
            .json(body);
        if let Some(key) = &self.api_key {
            request = request.bearer_auth(key);
        }
        request.send().await.map_err(|e| {
            Error::Network(format!("The AI server didn't respond: {}", e.without_url()))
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

        let mut response = None;
        if self.openrouter {
            // Only use hosts that honor the answer schema.
            body["provider"] = json!({ "require_parameters": true });
            // Tidying a title needs no reasoning, which many models do by default.
            let mut quick = body.clone();
            quick["reasoning"] = json!({ "effort": "none" });
            // Some models insist on reasoning (400), others have no such option,
            // leaving no host that supports it (404).
            response = Some(self.send(&quick).await?)
                .filter(|r| !matches!(r.status(), StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND));
        }
        let response = match response {
            Some(response) => response,
            None => self.send(&body).await?,
        };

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

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        thread,
    };

    use super::*;

    /// Models that insist on reasoning reject the request that turns it off.
    #[tokio::test]
    async fn retries_with_reasoning_when_it_cannot_be_turned_off() {
        // The HTTP client reads its proxy settings from here.
        let _ = config::Config::init();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let server = thread::spawn(move || {
            [
                ("400 Bad Request", r#"{"error":{"message":"mandatory"}}"#),
                ("200 OK", r#"{"choices":[{"message":{"content":"hi"}}]}"#),
            ]
            .map(|(status, answer)| {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let line = line.trim().to_lowercase();
                    if let Some(value) = line.strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                    if line.is_empty() {
                        break;
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{answer}",
                    answer.len()
                )
                .unwrap();
                serde_json::from_slice::<Value>(&body).unwrap()["reasoning"].clone()
            })
        });

        let backend = CompatibleAI::new(&base, None, "m".to_string())
            .unwrap()
            .with_openrouter_options();
        assert_eq!(backend.generate("hello").await.unwrap(), "hi");
        assert_eq!(
            server.join().unwrap(),
            [json!({ "effort": "none" }), Value::Null]
        );
    }
}
