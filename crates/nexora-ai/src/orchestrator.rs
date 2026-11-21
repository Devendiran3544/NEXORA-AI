use crate::cloud::{AnthropicProvider, GeminiProvider, OpenAiProvider};
use crate::error::{AiError, AiResult};
use crate::local::LocalSidecarProvider;
use crate::model_manager::ModelManager;
use crate::provider::{
    CompletionRequest, CompletionResponse, LlmProvider, ProviderHealth, StreamChunk,
};
use crate::resource_manager::ResourceManager;
use crate::router::{AiRouter, RoutingContext, RoutingDecision, RoutingMode};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};
use tracing::info;

pub struct AiOrchestrator {
    providers: RwLock<HashMap<String, Arc<dyn LlmProvider>>>,
    active_provider: RwLock<String>,
    routing_mode: RwLock<RoutingMode>,
    model_manager: Arc<ModelManager>,
    resource_manager: Arc<ResourceManager>,
    local_provider: Arc<LocalSidecarProvider>,
}

impl AiOrchestrator {
    pub fn new() -> Self {
        Self::with_options(None, 2048, 3)
    }

    pub fn with_options(
        models_dir: Option<PathBuf>,
        memory_ceiling_mb: usize,
        max_threads: usize,
    ) -> Self {
        let model_manager = Arc::new(ModelManager::new(models_dir));
        let resource_manager = Arc::new(ResourceManager::new(memory_ceiling_mb, max_threads));
        let local_provider = Arc::new(LocalSidecarProvider::new(8080));

        let mut map: HashMap<String, Arc<dyn LlmProvider>> = HashMap::new();
        map.insert("local_sidecar".to_string(), local_provider.clone());
        map.insert("openai".to_string(), Arc::new(OpenAiProvider::new(None)));
        map.insert("gemini".to_string(), Arc::new(GeminiProvider::new(None)));
        map.insert("anthropic".to_string(), Arc::new(AnthropicProvider::new()));

        Self {
            providers: RwLock::new(map),
            active_provider: RwLock::new("local_sidecar".to_string()),
            routing_mode: RwLock::new(RoutingMode::AutoHybrid),
            model_manager,
            resource_manager,
            local_provider,
        }
    }

    pub fn model_manager(&self) -> Arc<ModelManager> {
        self.model_manager.clone()
    }

    pub fn resource_manager(&self) -> Arc<ResourceManager> {
        self.resource_manager.clone()
    }

    pub fn local_provider(&self) -> Arc<LocalSidecarProvider> {
        self.local_provider.clone()
    }

    pub async fn set_routing_mode(&self, mode: RoutingMode) {
        let mut r = self.routing_mode.write().await;
        *r = mode;
        info!("Updated AI routing mode to {:?}", mode);
    }

    pub async fn get_routing_mode(&self) -> RoutingMode {
        *self.routing_mode.read().await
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

    pub async fn register_provider(&self, provider: Arc<dyn LlmProvider>) {
        let mut providers = self.providers.write().await;
        providers.insert(provider.provider_id().to_string(), provider);
    }

    pub async fn check_all_providers(&self) -> Vec<ProviderHealth> {
        let providers = self.providers.read().await;
        let mut list = Vec::new();
        for provider in providers.values() {
            if let Ok(health) = provider.health_check().await {
                list.push(health);
            }
        }
        list
    }

    pub async fn decide_route(
        &self,
        request: &CompletionRequest,
        offline_only_mode: bool,
        is_internet_available: bool,
        available_ram_mb: usize,
        cpu_pressure_pct: f32,
    ) -> AiResult<RoutingDecision> {
        let mode = self.get_routing_mode().await;
        let preferred_cloud = self.get_active_provider_id().await;
        let providers = self.providers.read().await;
        let local_ready = if let Some(local_p) = providers.get("local_sidecar") {
            local_p
                .health_check()
                .await
                .map(|h| h.is_available)
                .unwrap_or(false)
        } else {
            self.local_provider.is_worker_alive().await
        };
        let has_cloud_credentials = nexora_security::CredentialVault::read_secret(&preferred_cloud)
            .is_ok()
            || providers
                .get(&preferred_cloud)
                .map(|p| !p.is_local() && p.display_name().contains("Mock"))
                .unwrap_or(false);
        drop(providers);
        let local_active_model = self.model_manager.get_active_model_id().await;

        let ctx = RoutingContext {
            mode,
            offline_only_mode,
            is_internet_available,
            is_local_model_ready: local_ready,
            local_active_model,
            available_ram_mb,
            cpu_pressure_pct,
            preferred_cloud_provider: preferred_cloud,
            has_cloud_credentials,
        };

        AiRouter::select_route(request, &ctx)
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

        self.resource_manager.touch_activity().await;
        provider.complete(request).await
    }

    pub async fn execute_routed_completion(
        &self,
        mut request: CompletionRequest,
        offline_only_mode: bool,
        is_internet_available: bool,
        available_ram_mb: usize,
        cpu_pressure_pct: f32,
    ) -> AiResult<(CompletionResponse, RoutingDecision)> {
        let decision = self
            .decide_route(
                &request,
                offline_only_mode,
                is_internet_available,
                available_ram_mb,
                cpu_pressure_pct,
            )
            .await?;

        request.model = decision.model.clone();

        let providers = self.providers.read().await;
        let provider = providers
            .get(&decision.selected_provider_id)
            .ok_or_else(|| {
                AiError::Validation(format!(
                    "Routed provider '{}' not found in registry",
                    decision.selected_provider_id
                ))
            })?;

        self.resource_manager.touch_activity().await;
        let response = provider.complete(request).await?;
        Ok((response, decision))
    }

    pub async fn execute_stream_completion(
        &self,
        mut request: CompletionRequest,
        chunk_tx: mpsc::Sender<StreamChunk>,
        offline_only_mode: bool,
        is_internet_available: bool,
        available_ram_mb: usize,
        cpu_pressure_pct: f32,
    ) -> AiResult<(CompletionResponse, RoutingDecision)> {
        let decision = self
            .decide_route(
                &request,
                offline_only_mode,
                is_internet_available,
                available_ram_mb,
                cpu_pressure_pct,
            )
            .await?;

        request.model = decision.model.clone();

        let providers = self.providers.read().await;
        let provider = providers
            .get(&decision.selected_provider_id)
            .ok_or_else(|| {
                AiError::Validation(format!(
                    "Routed provider '{}' not found in registry",
                    decision.selected_provider_id
                ))
            })?;

        self.resource_manager.touch_activity().await;
        let response = provider.stream_complete(request, chunk_tx).await?;
        Ok((response, decision))
    }
}

impl Default for AiOrchestrator {
    fn default() -> Self {
        Self::new()
    }
}
