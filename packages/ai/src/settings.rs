//! AI connection chosen in the web UI.
//!
//! Stored beside the database, like the other credentials submitted through the
//! UI. It takes precedence over the `[ai]` server configuration, which stays the
//! fallback for installs that never open the AI page.

use std::{
    fs,
    io::{self, Write},
    path::Path,
};

use config::{
    models::{AiConfig, OllamaConfig, OpenRouterConfig},
    Config,
};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use shared::{errors::Error, types::SoundomeResult};

pub const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1/";
const OLLAMA_URL: &str = "http://localhost:11434/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    OpenRouter,
    /// Any other server speaking the OpenAI chat completions API.
    Custom,
    Ollama,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct AiSettings {
    pub enabled: bool,
    pub provider: Provider,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    /// Clean SoundCloud titles and artists while importing.
    #[serde(default = "yes")]
    pub clean_soundcloud: bool,
    /// Clean songs no metadata provider recognized, then look them up again.
    #[serde(default = "yes")]
    pub clean_unmatched: bool,
}

fn yes() -> bool {
    true
}

impl AiSettings {
    pub fn new(provider: Provider) -> Self {
        Self {
            enabled: true,
            provider,
            api_key: None,
            base_url: None,
            model: None,
            clean_soundcloud: true,
            clean_unmatched: true,
        }
    }

    /// Settings saved through the UI.
    pub fn stored() -> Option<Self> {
        let path = Config::get().ai_settings_path();
        let raw = fs::read_to_string(&path).ok()?;
        serde_json::from_str(&raw)
            .map_err(|e| tracing::warn!("Ignoring unreadable AI settings {path:?}: {e}"))
            .ok()
    }

    /// The first usable provider of the server configuration.
    pub fn from_server_config(config: &AiConfig) -> Option<Self> {
        config.provider_order.iter().find_map(|name| {
            let settings = match name.as_str() {
                "openrouter" => {
                    let c = config.openrouter.as_ref()?;
                    let official = c
                        .base_url
                        .as_deref()
                        .is_none_or(|url| url.contains("//openrouter.ai/"));
                    Self {
                        api_key: Some(c.api_key.clone()),
                        base_url: c.base_url.clone().filter(|_| !official),
                        model: c.model.clone(),
                        ..Self::new(if official {
                            Provider::OpenRouter
                        } else {
                            Provider::Custom
                        })
                    }
                }
                "ollama" => {
                    let c = config.ollama.as_ref()?;
                    let host = c.host.as_deref().unwrap_or("http://localhost");
                    Self {
                        base_url: Some(format!("{host}:{}", c.port.unwrap_or(11434))),
                        model: c.model.clone(),
                        ..Self::new(Provider::Ollama)
                    }
                }
                _ => return None,
            };
            Some(Self {
                enabled: config.enabled,
                ..settings
            })
        })
    }

    /// What is in effect: the UI's settings, else the server configuration's.
    pub fn current() -> Option<Self> {
        Self::stored().or_else(|| Self::from_server_config(&Config::get().ai))
    }

    pub fn store(&self) -> SoundomeResult<()> {
        write_private(
            &Config::get().ai_settings_path(),
            &serde_json::to_string(self)?,
        )
        .map_err(|e| Error::Custom(format!("Failed to store AI settings: {e}")))
    }

    pub fn clear() -> SoundomeResult<()> {
        match fs::remove_file(Config::get().ai_settings_path()) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                Err(Error::Custom(format!("Failed to remove AI settings: {e}")))
            }
            _ => Ok(()),
        }
    }

    /// API root, always ending in `/` so that endpoint paths append to it.
    pub fn url(&self) -> SoundomeResult<Url> {
        let invalid = |message: &str| Error::Config(message.to_string());
        let raw = match (self.provider, self.base_url.as_deref().map(str::trim)) {
            (Provider::OpenRouter, _) => OPENROUTER_URL,
            (_, Some(url)) if !url.is_empty() => url,
            (Provider::Ollama, _) => OLLAMA_URL,
            (Provider::Custom, _) => return Err(invalid("Enter the server's address.")),
        };
        let url = Url::parse(&format!("{}/", raw.trim_end_matches('/'))).map_err(|_| {
            invalid("That address isn't valid. It should look like https://example.com/v1.")
        })?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return Err(invalid("The address must start with https:// or http://."));
        }
        if !url.username().is_empty() || url.password().is_some() || raw.contains(['?', '#']) {
            return Err(invalid("Put the key in the key field, not in the address."));
        }
        Ok(url)
    }

    /// Translate into the configuration the backends are built from.
    pub fn to_config(&self) -> SoundomeResult<AiConfig> {
        let url = self.url()?;
        let mut config = AiConfig {
            enabled: self.enabled,
            ..AiConfig::default()
        };
        if self.provider == Provider::Ollama {
            config.provider_order = vec!["ollama".to_string()];
            config.ollama = Some(OllamaConfig {
                host: Some(format!(
                    "{}://{}",
                    url.scheme(),
                    url.host_str().unwrap_or("localhost")
                )),
                port: url.port_or_known_default(),
                model: self.model.clone(),
                timeout: None,
            });
        } else {
            config.provider_order = vec!["openrouter".to_string()];
            config.openrouter = Some(OpenRouterConfig {
                api_key: self.api_key.clone().unwrap_or_default(),
                model: self.model.clone(),
                provider: None,
                base_url: Some(url.to_string()),
                timeout: None,
            });
        }
        Ok(config)
    }
}

fn write_private(path: &Path, contents: &str) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(contents.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn custom(url: &str) -> AiSettings {
        AiSettings {
            base_url: Some(url.to_string()),
            ..AiSettings::new(Provider::Custom)
        }
    }

    #[test]
    fn keeps_the_path_of_a_custom_address() {
        for url in [
            "https://gw.example.com/openai/v1",
            " https://gw.example.com/openai/v1/ ",
        ] {
            let root = custom(url).url().unwrap();
            assert_eq!(
                root.join("chat/completions").unwrap().as_str(),
                "https://gw.example.com/openai/v1/chat/completions"
            );
        }
    }

    #[test]
    fn rejects_addresses_that_would_leak_or_fail() {
        for url in [
            "",
            "example.com/v1",
            "ftp://example.com",
            "file:///etc/passwd",
            "https://user:secret@example.com/v1",
            "https://example.com/v1?api_key=secret",
        ] {
            assert!(custom(url).url().is_err(), "{url}");
        }
        assert!(custom("http://192.168.1.20:4000/v1").url().is_ok());
    }

    #[test]
    fn openrouter_ignores_a_leftover_address() {
        let settings = AiSettings {
            base_url: Some("https://elsewhere.example/v1".into()),
            ..AiSettings::new(Provider::OpenRouter)
        };
        assert_eq!(settings.url().unwrap().as_str(), OPENROUTER_URL);
    }

    #[test]
    fn a_proxy_in_the_server_config_is_a_custom_provider() {
        let mut config = AiConfig {
            enabled: true,
            openrouter: Some(OpenRouterConfig {
                api_key: "sk-1234567890".into(),
                model: Some("gpt".into()),
                provider: None,
                base_url: Some("https://llm.example.com/v1/".into()),
                timeout: None,
            }),
            ..AiConfig::default()
        };
        let settings = AiSettings::from_server_config(&config).unwrap();
        assert_eq!(settings.provider, Provider::Custom);
        assert!(settings.enabled);

        config.openrouter.as_mut().unwrap().base_url = None;
        let settings = AiSettings::from_server_config(&config).unwrap();
        assert_eq!(settings.provider, Provider::OpenRouter);
    }

    #[test]
    fn ollama_address_becomes_host_and_port() {
        let settings = AiSettings {
            base_url: Some("http://192.168.1.10:11434".into()),
            ..AiSettings::new(Provider::Ollama)
        };
        let ollama = settings.to_config().unwrap().ollama.unwrap();
        assert_eq!(ollama.host.as_deref(), Some("http://192.168.1.10"));
        assert_eq!(ollama.port, Some(11434));
    }
}
