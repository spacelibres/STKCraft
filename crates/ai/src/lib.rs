//! AI provider layer. Default off; DeepSeek is the first provider behind a trait.
//! This crate never sends a request by itself and never logs secrets.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiConfig {
    pub enabled: bool,
    pub endpoint: String,
    pub model: String,
    pub api_key_env: String,
    pub send_standards_text: bool,
    pub send_scenario_context: bool,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: "https://api.deepseek.com/chat/completions".to_string(),
            model: "deepseek-chat".to_string(),
            api_key_env: "DEEPSEEK_API_KEY".to_string(),
            send_standards_text: false,
            send_scenario_context: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Error)]
pub enum AiError {
    #[error("AI is disabled")]
    Disabled,
    #[error("API key is missing (set {0} or the settings file)")]
    MissingKey(String),
    #[error("offline: no request was made")]
    Offline,
    #[error("invalid response: {0}")]
    InvalidResponse(String),
    #[error("provider error: {0}")]
    Provider(String),
}

pub trait Provider {
    fn chat(&self, messages: &[Message]) -> Result<String, AiError>;
}

#[derive(Clone, Debug, Serialize)]
pub struct ChatRequest<'a> {
    pub model: &'a str,
    pub messages: &'a [Message],
    pub stream: bool,
}

#[derive(Debug, Deserialize)]
pub struct ChatResponse {
    pub choices: Vec<Choice>,
}

#[derive(Debug, Deserialize)]
pub struct Choice {
    pub message: Message,
}

pub fn build_request<'a>(config: &'a AiConfig, messages: &'a [Message]) -> ChatRequest<'a> {
    ChatRequest { model: &config.model, messages, stream: false }
}

pub fn parse_response(body: &str) -> Result<String, AiError> {
    let response: ChatResponse = serde_json::from_str(body).map_err(|err| AiError::InvalidResponse(err.to_string()))?;
    response.choices.into_iter().next().map(|choice| choice.message.content).ok_or_else(|| AiError::InvalidResponse("empty choices".to_string()))
}

/// Resolve the key from the environment or an owner-only settings file; never log the value.
pub fn resolve_api_key(config: &AiConfig, settings_file: Option<&Path>) -> Result<String, AiError> {
    if let Ok(value) = std::env::var(&config.api_key_env) {
        if !value.trim().is_empty() {
            return Ok(value);
        }
    }
    if let Some(path) = settings_file {
        if let Ok(text) = std::fs::read_to_string(path) {
            for line in text.lines() {
                if let Some((key, value)) = line.split_once('=') {
                    if key.trim() == config.api_key_env && !value.trim().is_empty() {
                        return Ok(value.trim().to_string());
                    }
                }
            }
        }
    }
    Err(AiError::MissingKey(config.api_key_env.clone()))
}

#[derive(Default, Clone, Debug)]
pub struct MockProvider {
    pub reply: String,
}

impl Provider for MockProvider {
    fn chat(&self, _messages: &[Message]) -> Result<String, AiError> {
        Ok(self.reply.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_by_default() {
        let config = AiConfig::default();
        assert!(!config.enabled);
        assert!(!config.send_standards_text);
    }

    #[test]
    fn request_is_openai_compatible() {
        let config = AiConfig::default();
        let messages = vec![Message { role: "user".into(), content: "hi".into() }];
        let value = serde_json::to_value(build_request(&config, &messages)).unwrap_or_default();
        assert_eq!(value["model"], "deepseek-chat");
        assert_eq!(value["stream"], false);
    }

    #[test]
    fn parses_choice_content() {
        let body = r#"{"choices":[{"message":{"role":"assistant","content":"ok"}}]}"#;
        assert_eq!(parse_response(body).unwrap_or_default(), "ok");
        assert!(parse_response("{}").is_err());
    }

    #[test]
    fn mock_provider_returns_reply() {
        let provider = MockProvider { reply: "suggestion".to_string() };
        let out = provider.chat(&[]).unwrap_or_default();
        assert_eq!(out, "suggestion");
    }

    #[test]
    fn missing_key_is_an_error() {
        let config = AiConfig { api_key_env: "STKCRAFT_TEST_MISSING_KEY_12345".to_string(), ..AiConfig::default() };
        assert!(resolve_api_key(&config, None).is_err());
    }
}
