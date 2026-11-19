use crate::error::{AiError, AiResult};
use crate::provider::CompletionRequest;
use serde::{Deserialize, Serialize};
use tracing::info;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RoutingMode {
    LocalOnly,
    CloudOnly,
    #[default]
    AutoHybrid,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum TaskComplexity {
    SimpleQuery,
    CreativeWriting,
    CodeOrReasoning,
    ComplexAnalysis,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingDecision {
    pub selected_provider_id: String,
    pub model: String,
    pub reason: String,
    pub is_local: bool,
    pub privacy_enforced: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingContext {
    pub mode: RoutingMode,
    pub offline_only_mode: bool,
    pub is_internet_available: bool,
    pub is_local_model_ready: bool,
    pub local_active_model: String,
    pub available_ram_mb: usize,
    pub cpu_pressure_pct: f32,
    pub preferred_cloud_provider: String,
    pub has_cloud_credentials: bool,
}

pub struct TaskClassifier;

impl TaskClassifier {
    pub fn classify(request: &CompletionRequest) -> TaskComplexity {
        let total_chars: usize = request.messages.iter().map(|m| m.content.len()).sum();
        let last_prompt = request
            .messages
            .last()
            .map(|m| m.content.as_str())
            .unwrap_or_default();

        let has_code_fence = last_prompt.contains("```") || last_prompt.contains("    ");
        let has_code_keywords = last_prompt.contains("fn ")
            || last_prompt.contains("def ")
            || last_prompt.contains("class ")
            || last_prompt.contains("impl ")
            || last_prompt.contains("import ")
            || last_prompt.contains("SELECT ")
            || last_prompt.contains("WHERE ")
            || last_prompt.contains("const ");

        let has_deep_reasoning = last_prompt.contains("step-by-step")
            || last_prompt.contains("analyze")
            || last_prompt.contains("evaluate")
            || last_prompt.contains("prove")
            || last_prompt.contains("compare and contrast")
            || last_prompt.contains("architect");

        if has_code_fence || has_code_keywords {
            TaskComplexity::CodeOrReasoning
        } else if has_deep_reasoning || total_chars > 3000 {
            TaskComplexity::ComplexAnalysis
        } else if total_chars > 800 {
            TaskComplexity::CreativeWriting
        } else {
            TaskComplexity::SimpleQuery
        }
    }
}

pub struct AiRouter;

impl AiRouter {
    pub fn select_route(
        request: &CompletionRequest,
        ctx: &RoutingContext,
    ) -> AiResult<RoutingDecision> {
        info!(
            "Evaluating routing decision for request under mode '{:?}'",
            ctx.mode
        );

        match ctx.mode {
            RoutingMode::LocalOnly => {
                if !ctx.is_local_model_ready {
                    return Err(AiError::LocalWorkerOffline(
                        "Routing mode is strictly LOCAL_ONLY, but the local model is not loaded or offline. Cloud fallback is prohibited by policy."
                            .to_string(),
                    ));
                }

                Ok(RoutingDecision {
                    selected_provider_id: "local_sidecar".to_string(),
                    model: ctx.local_active_model.clone(),
                    reason:
                        "User selected LOCAL_ONLY routing mode. 100% on-device private processing."
                            .to_string(),
                    is_local: true,
                    privacy_enforced: true,
                })
            }

            RoutingMode::CloudOnly => {
                if ctx.offline_only_mode {
                    return Err(AiError::PrivacyViolation(
                        "CLOUD_ONLY requested, but the global 'offline_only_mode' privacy switch is enabled."
                            .to_string(),
                    ));
                }

                if !ctx.is_internet_available {
                    return Err(AiError::Network(
                        reqwest::Client::new().get("").build().unwrap_err(),
                    ));
                }

                if !ctx.has_cloud_credentials {
                    return Err(AiError::MissingApiKey(ctx.preferred_cloud_provider.clone()));
                }

                let model =
                    Self::resolve_cloud_model(&ctx.preferred_cloud_provider, &request.model);
                Ok(RoutingDecision {
                    selected_provider_id: ctx.preferred_cloud_provider.clone(),
                    model,
                    reason: "User selected CLOUD_ONLY routing mode.".to_string(),
                    is_local: false,
                    privacy_enforced: false,
                })
            }

            RoutingMode::AutoHybrid => {
                // 1. Strict Privacy Check: If user turned on offline_only_mode, NEVER route to cloud
                if ctx.offline_only_mode {
                    if !ctx.is_local_model_ready {
                        return Err(AiError::LocalWorkerOffline(
                            "AUTO_HYBRID: Offline privacy mode is active, but local AI engine is not ready."
                                .to_string(),
                        ));
                    }
                    return Ok(RoutingDecision {
                        selected_provider_id: "local_sidecar".to_string(),
                        model: ctx.local_active_model.clone(),
                        reason: "Privacy policy (offline_only_mode) enforced. Routed to local offline AI."
                            .to_string(),
                        is_local: true,
                        privacy_enforced: true,
                    });
                }

                // 2. Connectivity check: If internet is offline, route to local
                if !ctx.is_internet_available {
                    if !ctx.is_local_model_ready {
                        return Err(AiError::LocalWorkerOffline(
                            "Internet is unavailable and local AI engine is not ready.".to_string(),
                        ));
                    }
                    return Ok(RoutingDecision {
                        selected_provider_id: "local_sidecar".to_string(),
                        model: ctx.local_active_model.clone(),
                        reason: "Network offline. Automatically routed to local edge engine."
                            .to_string(),
                        is_local: true,
                        privacy_enforced: true,
                    });
                }

                // 3. Hardware Resource Constraints: If local RAM is critically exhausted (< 600 MB)
                if ctx.available_ram_mb < 600 && ctx.has_cloud_credentials {
                    let model =
                        Self::resolve_cloud_model(&ctx.preferred_cloud_provider, &request.model);
                    return Ok(RoutingDecision {
                        selected_provider_id: ctx.preferred_cloud_provider.clone(),
                        model,
                        reason: format!(
                            "Local system RAM pressure is critical ({} MB available). Offloading to cloud to prevent system memory exhaustion.",
                            ctx.available_ram_mb
                        ),
                        is_local: false,
                        privacy_enforced: false,
                    });
                }

                // 4. Local Model Availability: If local model is not loaded but cloud is configured
                if !ctx.is_local_model_ready && ctx.has_cloud_credentials {
                    let model =
                        Self::resolve_cloud_model(&ctx.preferred_cloud_provider, &request.model);
                    return Ok(RoutingDecision {
                        selected_provider_id: ctx.preferred_cloud_provider.clone(),
                        model,
                        reason: "Local model is currently unloaded/unavailable. Routed to configured cloud provider."
                            .to_string(),
                        is_local: false,
                        privacy_enforced: false,
                    });
                }

                // 5. Intelligent Task Classification
                let complexity = TaskClassifier::classify(request);
                match complexity {
                    TaskComplexity::SimpleQuery | TaskComplexity::CreativeWriting => {
                        // Edge-first preference: Simple interactions run locally with 0 latency & 100% privacy
                        if ctx.is_local_model_ready {
                            Ok(RoutingDecision {
                                selected_provider_id: "local_sidecar".to_string(),
                                model: ctx.local_active_model.clone(),
                                reason: "Standard conversational task: routed to local engine for zero-latency private execution."
                                    .to_string(),
                                is_local: true,
                                privacy_enforced: true,
                            })
                        } else if ctx.has_cloud_credentials {
                            let model = Self::resolve_cloud_model(
                                &ctx.preferred_cloud_provider,
                                &request.model,
                            );
                            Ok(RoutingDecision {
                                selected_provider_id: ctx.preferred_cloud_provider.clone(),
                                model,
                                reason: "Local engine not active; routed to cloud.".to_string(),
                                is_local: false,
                                privacy_enforced: false,
                            })
                        } else {
                            Err(AiError::LocalWorkerOffline(
                                "Local AI is offline and no cloud credentials are configured."
                                    .to_string(),
                            ))
                        }
                    }

                    TaskComplexity::CodeOrReasoning | TaskComplexity::ComplexAnalysis => {
                        // Complex task: If cloud credentials available, cloud provides higher capability
                        if ctx.has_cloud_credentials {
                            let model = Self::resolve_cloud_model(
                                &ctx.preferred_cloud_provider,
                                &request.model,
                            );
                            Ok(RoutingDecision {
                                selected_provider_id: ctx.preferred_cloud_provider.clone(),
                                model,
                                reason: format!(
                                    "Complex task detected ({:?}): routed to high-capacity cloud model for optimal reasoning.",
                                    complexity
                                ),
                                is_local: false,
                                privacy_enforced: false,
                            })
                        } else if ctx.is_local_model_ready {
                            Ok(RoutingDecision {
                                selected_provider_id: "local_sidecar".to_string(),
                                model: ctx.local_active_model.clone(),
                                reason: "Complex task requested, but no cloud credentials configured; executed on local model."
                                    .to_string(),
                                is_local: true,
                                privacy_enforced: true,
                            })
                        } else {
                            Err(AiError::LocalWorkerOffline(
                                "Cannot route request: Local model is offline and no cloud credentials exist."
                                    .to_string(),
                            ))
                        }
                    }
                }
            }
        }
    }

    fn resolve_cloud_model(provider: &str, requested_model: &str) -> String {
        if !requested_model.is_empty() && requested_model != "default" {
            return requested_model.to_string();
        }

        match provider {
            "openai" => "gpt-4o-mini".to_string(),
            "gemini" => "gemini-1.5-flash".to_string(),
            "anthropic" => "claude-3-5-sonnet-20241022".to_string(),
            _ => "default".to_string(),
        }
    }
}
