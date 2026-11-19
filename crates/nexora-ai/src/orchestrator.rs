use crate::cloud::{AnthropicProvider, OpenAiProvider};
use crate::error::{AiError, AiResult};
use crate::local::LocalSidecarProvider;
use crate::provider::{CompletionRequest, CompletionResponse, LlmProvider};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::info;

pub struct AiOrchestrator {
    providers: RwLock<HashMap<String, Arc<dyn LlmProvider>>>,
    active_provider: RwLock<String>,
}

impl AiOrchestrator {
    pub fn new() -> Self {
        let mut map: HashMap<String, Arc<dyn LlmProvider>> = HashMap::new();

        map.insert(
            "local_sidecar".to_string(),
            Arc::new(LocalSidecarProvider::new(8080)),
        );
        map.insert("openai".to_string(), Arc::new(OpenAiProvider::new(None)));
        map.insert("anthropic".to_string(), Arc::new(AnthropicProvider::new()));

        Self {
            providers: RwLock::new(map),
            active_provider: RwLock::new("local_sidecar".to_string()),
        }
    }

    pub async fn set_active_provider(&self, provider_id: &str) -> AiResult<()> {
        let providers = self.providers.read().await;
        if !providers.contains_key(provider_id) {
            return Err(AiError::Validation(format!(
                "Provider '{}' is not registered in orchestrator",
                provider_id
            )));
        }
        let mut active = self.active_provider.write().await;
        *active = provider_id.to_string();
        info!("Switched active AI provider to '{}'", provider_id);
        Ok(())
    }

    pub async fn get_active_provider_id(&self) -> String {
        self.active_provider.read().await.clone()
    }

    pub async fn execute_completion(
        &self,
        request: CompletionRequest,
    ) -> AiResult<CompletionResponse> {
        let active_id = self.get_active_provider_id().await;
        let providers = self.providers.read().await;

        let provider = providers.get(&active_id).ok_or_else(|| {
            AiError::Validation(format!("Active provider '{}' not found", active_id))
        })?;

        provider.complete(request).await
    }
}

impl Default for AiOrchestrator {
    fn default() -> Self {
        Self::new()
    }
}
