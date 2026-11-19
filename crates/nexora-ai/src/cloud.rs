use crate::error::{AiError, AiResult};
use crate::provider::{CompletionRequest, CompletionResponse, LlmProvider};
use async_trait::async_trait;
use nexora_security::CredentialVault;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use serde_json::json;
use std::time::Instant;
use tracing::info;

// --- OpenAI Provider ---

pub struct OpenAiProvider {
    client: reqwest::Client,
    endpoint: String,
}

impl OpenAiProvider {
    pub fn new(custom_endpoint: Option<String>) -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(45))
                .build()
                .unwrap(),
            endpoint: custom_endpoint
                .unwrap_or_else(|| "https://api.openai.com/v1/chat/completions".to_string()),
        }
    }
}

#[async_trait]
impl LlmProvider for OpenAiProvider {
    fn provider_id(&self) -> &str {
        "openai"
    }

    fn display_name(&self) -> &str {
        "OpenAI (Cloud)"
    }

    fn is_local(&self) -> bool {
        false
    }

    async fn complete(&self, request: CompletionRequest) -> AiResult<CompletionResponse> {
        let api_key = CredentialVault::read_secret("openai")
            .map_err(|_| AiError::MissingApiKey("openai".to_string()))?;

        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        let auth_val = format!("Bearer {}", *api_key);
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&auth_val).map_err(|e| AiError::Validation(e.to_string()))?,
        );

        let body = json!({
            "model": request.model,
            "messages": request.messages,
            "temperature": request.temperature.unwrap_or(0.7),
            "max_tokens": request.max_tokens.unwrap_or(2048),
        });

        let start = Instant::now();
        info!("Dispatching inference to OpenAI model {}", request.model);

        let resp = self
            .client
            .post(&self.endpoint)
            .headers(headers)
            .json(&body)
            .send()
            .await?;

        let status = resp.status().as_u16();
        if status != 200 {
            let error_text = resp.text().await.unwrap_or_default();
            return Err(AiError::ProviderApi {
                status,
                message: error_text,
            });
        }

        let resp_json: serde_json::Value = resp.json().await?;
        let latency_ms = start.elapsed().as_millis() as u64;

        let content = resp_json["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_string();

        let prompt_tokens = resp_json["usage"]["prompt_tokens"].as_u64().unwrap_or(0) as usize;
        let completion_tokens = resp_json["usage"]["completion_tokens"]
            .as_u64()
            .unwrap_or(0) as usize;

        Ok(CompletionResponse {
            content,
            model: request.model,
            prompt_tokens,
            completion_tokens,
            latency_ms,
        })
    }
}

// --- Anthropic Provider ---

pub struct AnthropicProvider {
    client: reqwest::Client,
    endpoint: String,
}

impl AnthropicProvider {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(45))
                .build()
                .unwrap(),
            endpoint: "https://api.anthropic.com/v1/messages".to_string(),
        }
    }
}

impl Default for AnthropicProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl LlmProvider for AnthropicProvider {
    fn provider_id(&self) -> &str {
        "anthropic"
    }

    fn display_name(&self) -> &str {
        "Anthropic Claude (Cloud)"
    }

    fn is_local(&self) -> bool {
        false
    }

    async fn complete(&self, request: CompletionRequest) -> AiResult<CompletionResponse> {
        let api_key = CredentialVault::read_secret("anthropic")
            .map_err(|_| AiError::MissingApiKey("anthropic".to_string()))?;

        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(
            "x-api-key",
            HeaderValue::from_str(&api_key).map_err(|e| AiError::Validation(e.to_string()))?,
        );
        headers.insert("anthropic-version", HeaderValue::from_static("2023-06-01"));

        let body = json!({
            "model": request.model,
            "messages": request.messages,
            "max_tokens": request.max_tokens.unwrap_or(2048),
            "temperature": request.temperature.unwrap_or(0.7)
        });

        let start = Instant::now();
        let resp = self
            .client
            .post(&self.endpoint)
            .headers(headers)
            .json(&body)
            .send()
            .await?;

        let status = resp.status().as_u16();
        if status != 200 {
            let error_text = resp.text().await.unwrap_or_default();
            return Err(AiError::ProviderApi {
                status,
                message: error_text,
            });
        }

        let resp_json: serde_json::Value = resp.json().await?;
        let latency_ms = start.elapsed().as_millis() as u64;

        let content = resp_json["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let prompt_tokens = resp_json["usage"]["input_tokens"].as_u64().unwrap_or(0) as usize;
        let completion_tokens = resp_json["usage"]["output_tokens"].as_u64().unwrap_or(0) as usize;

        Ok(CompletionResponse {
            content,
            model: request.model,
            prompt_tokens,
            completion_tokens,
            latency_ms,
        })
    }
}
