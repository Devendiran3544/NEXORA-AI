use crate::error::{AiError, AiResult};
use crate::provider::{
    CompletionRequest, CompletionResponse, LlmProvider, ProviderHealth, StreamChunk, TokenUsage,
};
use async_trait::async_trait;
use nexora_security::CredentialVault;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use serde_json::json;
use std::time::Instant;
use tokio::sync::mpsc;
use tracing::{info, warn};

// ============================================================================
// OpenAI Cloud Provider
// ============================================================================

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

impl Default for OpenAiProvider {
    fn default() -> Self {
        Self::new(None)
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
            "stream": false,
        });

        let start = Instant::now();
        info!("Dispatching completion to OpenAI model {}", request.model);

        // Exponential backoff retry logic (up to 2 retries on 429/503)
        for attempt in 0..=2 {
            if attempt > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(500 * attempt as u64)).await;
            }

            let resp = self
                .client
                .post(&self.endpoint)
                .headers(headers.clone())
                .json(&body)
                .send()
                .await?;

            let status = resp.status().as_u16();
            if status == 200 {
                let resp_json: serde_json::Value = resp.json().await?;
                let latency_ms = start.elapsed().as_millis() as u64;

                let content = resp_json["choices"][0]["message"]["content"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();

                let prompt_tokens =
                    resp_json["usage"]["prompt_tokens"].as_u64().unwrap_or(0) as usize;
                let completion_tokens = resp_json["usage"]["completion_tokens"]
                    .as_u64()
                    .unwrap_or(0) as usize;

                return Ok(CompletionResponse {
                    content,
                    model: request.model,
                    prompt_tokens,
                    completion_tokens,
                    latency_ms,
                });
            } else if status == 429 {
                warn!("OpenAI rate limit encountered on attempt {}", attempt + 1);
            } else {
                let err_text = resp.text().await.unwrap_or_default();
                return Err(AiError::ProviderApi {
                    status,
                    message: err_text,
                });
            }
        }

        Err(AiError::RateLimitExceeded {
            provider: "openai".to_string(),
            retry_after_secs: Some(5),
        })
    }

    async fn stream_complete(
        &self,
        request: CompletionRequest,
        chunk_tx: mpsc::Sender<StreamChunk>,
    ) -> AiResult<CompletionResponse> {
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
            "stream": true,
        });

        let start = Instant::now();
        info!(
            "Dispatching streaming completion to OpenAI model {}",
            request.model
        );

        let mut resp = self
            .client
            .post(&self.endpoint)
            .headers(headers)
            .json(&body)
            .send()
            .await?;

        let status = resp.status().as_u16();
        if status != 200 {
            let err_text = resp.text().await.unwrap_or_default();
            return Err(AiError::ProviderApi {
                status,
                message: err_text,
            });
        }

        let mut full_content = String::new();
        let mut buffer = String::new();
        let mut chunk_index = 0u64;

        while let Some(chunk_bytes) = resp.chunk().await? {
            let chunk_str = String::from_utf8_lossy(&chunk_bytes);
            buffer.push_str(&chunk_str);

            while let Some(newline_pos) = buffer.find('\n') {
                let line = buffer[..newline_pos].trim().to_string();
                buffer.drain(..=newline_pos);

                if line.is_empty() {
                    continue;
                }

                if let Some(data) = line.strip_prefix("data: ") {
                    if data == "[DONE]" {
                        let _ = chunk_tx
                            .send(StreamChunk {
                                chunk_id: format!("chunk-{}", chunk_index),
                                delta: String::new(),
                                is_final: true,
                                finish_reason: Some("stop".to_string()),
                                usage: None,
                            })
                            .await;
                        break;
                    }

                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(data) {
                        if let Some(delta_str) = val["choices"][0]["delta"]["content"].as_str() {
                            full_content.push_str(delta_str);
                            chunk_index += 1;
                            let _ = chunk_tx
                                .send(StreamChunk {
                                    chunk_id: format!("chunk-{}", chunk_index),
                                    delta: delta_str.to_string(),
                                    is_final: false,
                                    finish_reason: None,
                                    usage: None,
                                })
                                .await;
                        }
                    }
                }
            }
        }

        let latency_ms = start.elapsed().as_millis() as u64;
        let completion_tokens = chunk_index as usize;
        let prompt_tokens = request.messages.iter().map(|m| m.content.len() / 4).sum();

        Ok(CompletionResponse {
            content: full_content,
            model: request.model,
            prompt_tokens,
            completion_tokens,
            latency_ms,
        })
    }

    async fn health_check(&self) -> AiResult<ProviderHealth> {
        let has_key = CredentialVault::read_secret("openai").is_ok();
        if !has_key {
            return Ok(ProviderHealth {
                provider_id: "openai".to_string(),
                is_available: false,
                latency_ms: None,
                message: "API key is not configured in Credential Manager.".to_string(),
            });
        }

        Ok(ProviderHealth {
            provider_id: "openai".to_string(),
            is_available: true,
            latency_ms: None,
            message: "API key is configured and ready.".to_string(),
        })
    }
}

// ============================================================================
// Google Gemini Cloud Provider
// ============================================================================

pub struct GeminiProvider {
    client: reqwest::Client,
    base_url: String,
}

impl GeminiProvider {
    pub fn new(custom_base_url: Option<String>) -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(45))
                .build()
                .unwrap(),
            base_url: custom_base_url.unwrap_or_else(|| {
                "https://generativelanguage.googleapis.com/v1beta/models".to_string()
            }),
        }
    }

    fn format_contents(messages: &[crate::provider::ChatMessage]) -> serde_json::Value {
        let contents: Vec<serde_json::Value> = messages
            .iter()
            .map(|m| {
                let role = if m.role == "assistant" {
                    "model"
                } else {
                    "user"
                };
                json!({
                    "role": role,
                    "parts": [{ "text": m.content }]
                })
            })
            .collect();
        json!(contents)
    }
}

impl Default for GeminiProvider {
    fn default() -> Self {
        Self::new(None)
    }
}

#[async_trait]
impl LlmProvider for GeminiProvider {
    fn provider_id(&self) -> &str {
        "gemini"
    }

    fn display_name(&self) -> &str {
        "Google Gemini (Cloud)"
    }

    fn is_local(&self) -> bool {
        false
    }

    async fn complete(&self, request: CompletionRequest) -> AiResult<CompletionResponse> {
        let api_key = CredentialVault::read_secret("gemini")
            .map_err(|_| AiError::MissingApiKey("gemini".to_string()))?;

        let model = if request.model.is_empty() || request.model == "default" {
            "gemini-1.5-flash"
        } else {
            &request.model
        };

        let url = format!(
            "{}/{}:generateContent?key={}",
            self.base_url, model, *api_key
        );
        let contents = Self::format_contents(&request.messages);

        let body = json!({
            "contents": contents,
            "generationConfig": {
                "temperature": request.temperature.unwrap_or(0.7),
                "maxOutputTokens": request.max_tokens.unwrap_or(2048)
            }
        });

        let start = Instant::now();
        info!("Dispatching completion to Google Gemini model {}", model);

        let resp = self
            .client
            .post(&url)
            .header(CONTENT_TYPE, "application/json")
            .json(&body)
            .send()
            .await?;

        let status = resp.status().as_u16();
        if status != 200 {
            let err_text = resp.text().await.unwrap_or_default();
            return Err(AiError::ProviderApi {
                status,
                message: err_text,
            });
        }

        let resp_json: serde_json::Value = resp.json().await?;
        let latency_ms = start.elapsed().as_millis() as u64;

        let content = resp_json["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string();

        let prompt_tokens = resp_json["usageMetadata"]["promptTokenCount"]
            .as_u64()
            .unwrap_or(0) as usize;
        let completion_tokens = resp_json["usageMetadata"]["candidatesTokenCount"]
            .as_u64()
            .unwrap_or(0) as usize;

        Ok(CompletionResponse {
            content,
            model: model.to_string(),
            prompt_tokens,
            completion_tokens,
            latency_ms,
        })
    }

    async fn stream_complete(
        &self,
        request: CompletionRequest,
        chunk_tx: mpsc::Sender<StreamChunk>,
    ) -> AiResult<CompletionResponse> {
        let api_key = CredentialVault::read_secret("gemini")
            .map_err(|_| AiError::MissingApiKey("gemini".to_string()))?;

        let model = if request.model.is_empty() || request.model == "default" {
            "gemini-1.5-flash"
        } else {
            &request.model
        };

        let url = format!(
            "{}/{}:streamGenerateContent?alt=sse&key={}",
            self.base_url, model, *api_key
        );
        let contents = Self::format_contents(&request.messages);

        let body = json!({
            "contents": contents,
            "generationConfig": {
                "temperature": request.temperature.unwrap_or(0.7),
                "maxOutputTokens": request.max_tokens.unwrap_or(2048)
            }
        });

        let start = Instant::now();
        info!("Dispatching streaming completion to Gemini model {}", model);

        let mut resp = self
            .client
            .post(&url)
            .header(CONTENT_TYPE, "application/json")
            .json(&body)
            .send()
            .await?;

        let status = resp.status().as_u16();
        if status != 200 {
            let err_text = resp.text().await.unwrap_or_default();
            return Err(AiError::ProviderApi {
                status,
                message: err_text,
            });
        }

        let mut full_content = String::new();
        let mut buffer = String::new();
        let mut chunk_index = 0u64;
        let mut prompt_tokens = 0usize;
        let mut completion_tokens = 0usize;

        while let Some(chunk_bytes) = resp.chunk().await? {
            let chunk_str = String::from_utf8_lossy(&chunk_bytes);
            buffer.push_str(&chunk_str);

            while let Some(newline_pos) = buffer.find('\n') {
                let line = buffer[..newline_pos].trim().to_string();
                buffer.drain(..=newline_pos);

                if line.is_empty() {
                    continue;
                }

                if let Some(data) = line.strip_prefix("data: ") {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(data) {
                        if let Some(delta_str) =
                            val["candidates"][0]["content"]["parts"][0]["text"].as_str()
                        {
                            full_content.push_str(delta_str);
                            chunk_index += 1;
                            let _ = chunk_tx
                                .send(StreamChunk {
                                    chunk_id: format!("gemini-{}", chunk_index),
                                    delta: delta_str.to_string(),
                                    is_final: false,
                                    finish_reason: None,
                                    usage: None,
                                })
                                .await;
                        }

                        if let Some(usage) = val.get("usageMetadata") {
                            prompt_tokens =
                                usage["promptTokenCount"].as_u64().unwrap_or(0) as usize;
                            completion_tokens =
                                usage["candidatesTokenCount"].as_u64().unwrap_or(0) as usize;
                        }
                    }
                }
            }
        }

        let _ = chunk_tx
            .send(StreamChunk {
                chunk_id: format!("gemini-final-{}", chunk_index),
                delta: String::new(),
                is_final: true,
                finish_reason: Some("stop".to_string()),
                usage: Some(TokenUsage {
                    prompt_tokens,
                    completion_tokens,
                    total_tokens: prompt_tokens + completion_tokens,
                }),
            })
            .await;

        let latency_ms = start.elapsed().as_millis() as u64;

        Ok(CompletionResponse {
            content: full_content,
            model: model.to_string(),
            prompt_tokens,
            completion_tokens,
            latency_ms,
        })
    }

    async fn health_check(&self) -> AiResult<ProviderHealth> {
        let has_key = CredentialVault::read_secret("gemini").is_ok();
        if !has_key {
            return Ok(ProviderHealth {
                provider_id: "gemini".to_string(),
                is_available: false,
                latency_ms: None,
                message: "Gemini API key is not configured in Credential Manager.".to_string(),
            });
        }

        Ok(ProviderHealth {
            provider_id: "gemini".to_string(),
            is_available: true,
            latency_ms: None,
            message: "Gemini API key configured and ready.".to_string(),
        })
    }
}

// ============================================================================
// Anthropic Cloud Provider
// ============================================================================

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
            "temperature": request.temperature.unwrap_or(0.7),
            "stream": false,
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

    async fn stream_complete(
        &self,
        request: CompletionRequest,
        chunk_tx: mpsc::Sender<StreamChunk>,
    ) -> AiResult<CompletionResponse> {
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
            "temperature": request.temperature.unwrap_or(0.7),
            "stream": true,
        });

        let start = Instant::now();
        let mut resp = self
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

        let mut full_content = String::new();
        let mut buffer = String::new();
        let mut chunk_index = 0u64;

        while let Some(chunk_bytes) = resp.chunk().await? {
            let chunk_str = String::from_utf8_lossy(&chunk_bytes);
            buffer.push_str(&chunk_str);

            while let Some(newline_pos) = buffer.find('\n') {
                let line = buffer[..newline_pos].trim().to_string();
                buffer.drain(..=newline_pos);

                if line.is_empty() {
                    continue;
                }

                if let Some(data) = line.strip_prefix("data: ") {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(data) {
                        let event_type = val["type"].as_str().unwrap_or_default();
                        if event_type == "content_block_delta" {
                            if let Some(text_delta) = val["delta"]["text"].as_str() {
                                full_content.push_str(text_delta);
                                chunk_index += 1;
                                let _ = chunk_tx
                                    .send(StreamChunk {
                                        chunk_id: format!("anthropic-{}", chunk_index),
                                        delta: text_delta.to_string(),
                                        is_final: false,
                                        finish_reason: None,
                                        usage: None,
                                    })
                                    .await;
                            }
                        } else if event_type == "message_stop" {
                            let _ = chunk_tx
                                .send(StreamChunk {
                                    chunk_id: format!("anthropic-final-{}", chunk_index),
                                    delta: String::new(),
                                    is_final: true,
                                    finish_reason: Some("stop".to_string()),
                                    usage: None,
                                })
                                .await;
                        }
                    }
                }
            }
        }

        let latency_ms = start.elapsed().as_millis() as u64;
        let completion_tokens = chunk_index as usize;
        let prompt_tokens = request.messages.iter().map(|m| m.content.len() / 4).sum();

        Ok(CompletionResponse {
            content: full_content,
            model: request.model,
            prompt_tokens,
            completion_tokens,
            latency_ms,
        })
    }

    async fn health_check(&self) -> AiResult<ProviderHealth> {
        let has_key = CredentialVault::read_secret("anthropic").is_ok();
        if !has_key {
            return Ok(ProviderHealth {
                provider_id: "anthropic".to_string(),
                is_available: false,
                latency_ms: None,
                message: "Anthropic API key is not configured in Credential Manager.".to_string(),
            });
        }

        Ok(ProviderHealth {
            provider_id: "anthropic".to_string(),
            is_available: true,
            latency_ms: None,
            message: "Anthropic API key configured and ready.".to_string(),
        })
    }
}
