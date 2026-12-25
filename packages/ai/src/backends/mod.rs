pub mod compatible;
pub mod ollama;
pub mod openrouter;

use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use shared::{errors::Error, types::SoundomeResult, utils::json::generate_json_schema};

use crate::prompts::prompt_with_data;

/// A prompt and answer schema for strict structured output.
///
/// Strict mode requires an object at the schema root: OpenAI-compatible proxies
/// (LiteLLM, and OpenAI itself) reject `"type": "array"` outright, so a batch
/// request is wrapped in a single `items` property and unwrapped from the response.
pub(crate) struct StructuredRequest {
    pub prompt: String,
    pub schema: Value,
    wrapped: bool,
}

impl StructuredRequest {
    pub fn new<T: schemars::JsonSchema + Serialize>(
        prompt: &str,
        data: &T,
    ) -> SoundomeResult<Self> {
        let mut prompt = prompt_with_data(prompt, data)?;
        let raw_schema = generate_json_schema(data);
        let wrapped = raw_schema.get("type").and_then(|t| t.as_str()) == Some("array");

        let schema = if wrapped {
            prompt.push_str(
                "\n\nReturn a JSON object of the form {\"items\": [ ... ]} containing every \
                 result in the \"items\" array.",
            );
            serde_json::json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["items"],
                "properties": { "items": raw_schema },
            })
        } else {
            raw_schema
        };

        Ok(Self {
            prompt,
            schema,
            wrapped,
        })
    }

    pub fn parse<T: DeserializeOwned>(&self, response: Value) -> SoundomeResult<T> {
        let payload = if self.wrapped {
            response.get("items").cloned().ok_or_else(|| {
                Error::Network("Structured response is missing the \"items\" array".to_string())
            })?
        } else {
            response
        };
        serde_json::from_value(payload).map_err(Error::Json)
    }
}
