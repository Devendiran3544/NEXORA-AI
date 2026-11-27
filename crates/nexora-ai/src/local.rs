use crate::error::{AiError, AiResult};
use crate::provider::{
    CompletionRequest, CompletionResponse, LlmProvider, ProviderHealth, StreamChunk,
};
use async_trait::async_trait;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use reqwest::Client;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::{mpsc, RwLock};
use tracing::info;

pub struct LocalSidecarProvider {
    client: Client,
    endpoint: String,
    base_url: String,
    auth_token: Arc<RwLock<Option<String>>>,
}

impl LocalSidecarProvider {
    pub fn new(port: u16) -> Self {
        let base_url = format!("http://127.0.0.1:{}", port);
        let endpoint = format!("{}/v1/chat/completions", base_url);
        Self {
            client: Client::builder()
                .no_proxy()
                .timeout(std::time::Duration::from_secs(120))
                .build()
                .unwrap(),
            endpoint,
            base_url,
            auth_token: Arc::new(RwLock::new(None)),
        }
    }

    pub async fn set_auth_token(&self, token: String) {
        let mut t = self.auth_token.write().await;
        *t = Some(token);
    }

    async fn get_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        if let Some(token) = self.auth_token.read().await.as_ref() {
            let auth_str = format!("Bearer {}", token);
            if let Ok(val) = HeaderValue::from_str(&auth_str) {
                headers.insert(AUTHORIZATION, val);
            }
        }
        headers
    }

    pub async fn is_worker_alive(&self) -> bool {
        let health_url = format!("{}/health", self.base_url);
        let headers = self.get_headers().await;
        match self
            .client
            .get(&health_url)
            .headers(headers)
            .timeout(std::time::Duration::from_millis(500))
            .send()
            .await
        {
            Ok(resp) => resp.status().is_success(),
            Err(_) => false,
        }
    }

    pub async fn load_model(
        &self,
        model_id: &str,
        model_path: &str,
        n_threads: usize,
        n_ctx: usize,
    ) -> AiResult<()> {
        let url = format!("{}/v1/models/load", self.base_url);
        let headers = self.get_headers().await;
        let body = serde_json::json!({
            "model_id": model_id,
            "model_path": model_path,
            "n_threads": n_threads,
            "n_ctx": n_ctx,
        });

        let resp = self
            .client
            .post(&url)
            .headers(headers)
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                AiError::LocalWorkerOffline(format!("Failed to reach sidecar to load model: {}", e))
            })?;

        if !resp.status().is_success() {
            let err = resp.text().await.unwrap_or_default();
            return Err(AiError::ProviderApi {
                status: 500,
                message: format!("Sidecar model loading failed: {}", err),
            });
        }

        info!(
            "Successfully loaded model '{}' in sidecar process",
            model_id
        );
        Ok(())
    }

    pub async fn unload_model(&self) -> AiResult<()> {
        let url = format!("{}/v1/models/unload", self.base_url);
        let headers = self.get_headers().await;
        let _ = self.client.post(&url).headers(headers).send().await;
        info!("Unload signal sent to sidecar process");
        Ok(())
    }

    pub async fn abort_completion(&self, request_id: &str) -> AiResult<()> {
        let url = format!("{}/v1/chat/completions/abort", self.base_url);
        let headers = self.get_headers().await;
        let body = serde_json::json!({ "request_id": request_id });
        let _ = self
            .client
            .post(&url)
            .headers(headers)
            .json(&body)
            .send()
            .await;
        info!("Abort signal sent for request '{}'", request_id);
        Ok(())
    }
}

#[async_trait]
impl LlmProvider for LocalSidecarProvider {
    fn provider_id(&self) -> &str {
        "local_sidecar"
    }

    fn display_name(&self) -> &str {
        "NEXORA Edge Engine (Local Offline GGUF)"
    }

    fn is_local(&self) -> bool {
        true
    }

    async fn complete(&self, request: CompletionRequest) -> AiResult<CompletionResponse> {
        let start = Instant::now();
        info!(
            "Sending local inference request to sidecar at {}",
            self.endpoint
        );

        let body = serde_json::json!({
            "model": request.model,
            "messages": request.messages,
            "temperature": request.temperature.unwrap_or(0.7),
            "max_tokens": request.max_tokens.unwrap_or(1024),
            "stream": false,
        });

        let headers = self.get_headers().await;
        let resp = self
            .client
            .post(&self.endpoint)
            .headers(headers)
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                AiError::LocalWorkerOffline(format!(
                    "Local AI sidecar process unreachable at {}: {}. Ensure sidecar service is started.",
                    self.endpoint, e
                ))
            })?;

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

    async fn stream_complete(
        &self,
        request: CompletionRequest,
        chunk_tx: mpsc::Sender<StreamChunk>,
    ) -> AiResult<CompletionResponse> {
        let start = Instant::now();
        info!(
            "Sending streaming local inference request to sidecar at {}",
            self.endpoint
        );

        let body = serde_json::json!({
            "model": request.model,
            "messages": request.messages,
            "temperature": request.temperature.unwrap_or(0.7),
            "max_tokens": request.max_tokens.unwrap_or(1024),
            "stream": true,
        });

        let headers = self.get_headers().await;
        let mut resp = self
            .client
            .post(&self.endpoint)
            .headers(headers)
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                AiError::LocalWorkerOffline(format!(
                    "Local AI sidecar process unreachable at {}: {}",
                    self.endpoint, e
                ))
            })?;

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
        let mut stream_done = false;

        while let Some(chunk_bytes) = resp.chunk().await? {
            let chunk_str = String::from_utf8_lossy(&chunk_bytes);
            buffer.push_str(&chunk_str);

            while let Some(newline_pos) = buffer.find('\n') {
                let line = buffer[..newline_pos].trim().to_string();
                buffer.drain(..=newline_pos);

                if line.is_empty() {
                    continue;
                }

                if let Some(data) = line.strip_prefix("data:").map(str::trim) {
                    if data == "[DONE]" {
                        let _ = chunk_tx
                            .send(StreamChunk {
                                chunk_id: format!("local-chunk-{}", chunk_index),
                                delta: String::new(),
                                is_final: true,
                                finish_reason: Some("stop".to_string()),
                                usage: None,
                            })
                            .await;
                        stream_done = true;
                        break;
                    }

                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(data) {
                        if let Some(delta_str) = val["choices"][0]["delta"]["content"].as_str() {
                            full_content.push_str(delta_str);
                            chunk_index += 1;
                            let _ = chunk_tx
                                .send(StreamChunk {
                                    chunk_id: format!("local-chunk-{}", chunk_index),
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

            if stream_done {
                break;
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
        let is_alive = self.is_worker_alive().await;
        Ok(ProviderHealth {
            provider_id: "local_sidecar".to_string(),
            is_available: is_alive,
            latency_ms: if is_alive { Some(2) } else { None },
            message: if is_alive {
                "Local AI sidecar is running and healthy on localhost.".to_string()
            } else {
                "Local AI sidecar is offline or unloaded.".to_string()
            },
        })
    }
}
