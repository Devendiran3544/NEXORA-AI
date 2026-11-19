use crate::error::{AiError, AiResult};
use crate::provider::{CompletionRequest, CompletionResponse, LlmProvider};
use async_trait::async_trait;
use reqwest::Client;
use std::time::Instant;
use tracing::info;

pub struct LocalSidecarProvider {
    client: Client,
    endpoint: String,
}

impl LocalSidecarProvider {
    pub fn new(port: u16) -> Self {
        Self {
            client: Client::builder()
                .timeout(std::time::Duration::from_secs(60))
                .build()
                .unwrap(),
            endpoint: format!("http://127.0.0.1:{}/v1/chat/completions", port),
        }
    }

    pub async fn is_worker_alive(&self) -> bool {
        let health_url = self.endpoint.replace("/v1/chat/completions", "/health");
        match self.client.get(&health_url).send().await {
            Ok(resp) => resp.status().is_success(),
            Err(_) => false,
        }
    }
}

#[async_trait]
impl LlmProvider for LocalSidecarProvider {
    fn provider_id(&self) -> &str {
        "local_sidecar"
    }

    fn display_name(&self) -> &str {
        "NEXORA Edge Engine (Local Offline)"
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
        });

        let resp = self
            .client
            .post(&self.endpoint)
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                AiError::LocalWorkerOffline(format!(
                "Local AI sidecar process unreachable: {}. Ensure AI microservice is initialized.",
                e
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
}
