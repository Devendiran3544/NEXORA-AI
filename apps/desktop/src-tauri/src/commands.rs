use nexora_ai::{
    AiOrchestrator, ChatMessage, CompletionRequest, ContextManager, ExportFormat, ModelMetadata,
    ProviderHealth, ResourceSnapshot, RoutingMode, SidecarProcessManager, StorageUsageReport,
};
use nexora_core::{AppConfig, CoreEngine, HardwareWatchdog, SystemHealth};
use nexora_modules::{ModuleRegistry, ModuleSummary};
use nexora_security::{AuditLogger, Capability, CredentialVault, InputValidator, PermissionGuard};
use nexora_storage::{ConversationSummary, NewMessage, StorageEngine};
use nexora_voice::{
    AudioDeviceInfo, AudioUtterance, BargeInConfig, BargeInEnvironmentMode, ConversationManager,
    ConversationStatus, SttConfig, SttDownloadProgress, SttLanguage, SttManager, SttModelMetadata,
    SttStatus, SttTranscriptionResult, TtsConfig, TtsLanguage, TtsManager, TtsSpeakAccepted,
    TtsSpeakRequest, TtsStatus, TtsVoiceInfo, VoiceConfig, VoiceManager, VoiceStatus,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::{Emitter, State};
use tokio::sync::Mutex;

#[derive(Serialize, Deserialize)]
pub struct IpcResponse<T> {
    pub success: bool,
    pub data: Option<T>,
    pub error: Option<IpcError>,
}

#[derive(Serialize, Deserialize)]
pub struct IpcError {
    pub code: String,
    pub message: String,
    pub details: Option<String>,
}

pub struct AppState {
    pub engine: Mutex<CoreEngine>,
    pub storage: Arc<StorageEngine>,
    pub orchestrator: Arc<AiOrchestrator>,
    pub modules: Arc<ModuleRegistry>,
    pub audit: Arc<AuditLogger>,
    pub permissions: Arc<PermissionGuard>,
    pub sidecar: Arc<SidecarProcessManager>,
    pub voice_manager: Arc<VoiceManager>,
    pub stt_manager: Arc<SttManager>,
    pub tts_manager: Arc<TtsManager>,
    pub conversation_manager: Arc<ConversationManager>,
}

// ============================================================================
// Core & System Commands
// ============================================================================

#[tauri::command]
pub async fn get_system_health(
    state: State<'_, AppState>,
) -> Result<IpcResponse<SystemHealth>, String> {
    if let Err(err) = state
        .permissions
        .check("nexora.core", Capability::SystemTelemetryRead)
    {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "PERMISSION_DENIED".to_string(),
                message: err.to_string(),
                details: None,
            }),
        });
    }

    let mods = state.modules.list_modules().await;
    let active_count = mods
        .iter()
        .filter(|m| m.state == nexora_modules::ModuleState::Active)
        .count();

    match HardwareWatchdog::snapshot(active_count, true) {
        Ok(health) => Ok(IpcResponse {
            success: true,
            data: Some(health),
            error: None,
        }),
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "TELEMETRY_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn get_app_config(state: State<'_, AppState>) -> Result<IpcResponse<AppConfig>, String> {
    let engine = state.engine.lock().await;
    let config = engine.config().clone();
    Ok(IpcResponse {
        success: true,
        data: Some(config),
        error: None,
    })
}

#[tauri::command]
pub async fn save_app_config(
    state: State<'_, AppState>,
    config: AppConfig,
) -> Result<IpcResponse<()>, String> {
    let mem_ceiling = config.memory_ceiling_mb;
    let mut engine = state.engine.lock().await;
    match engine.update_config(config) {
        Ok(_) => {
            state
                .orchestrator
                .resource_manager()
                .set_memory_ceiling(mem_ceiling);
            Ok(IpcResponse {
                success: true,
                data: Some(()),
                error: None,
            })
        }
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "CONFIG_SAVE_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn list_modules(
    state: State<'_, AppState>,
) -> Result<IpcResponse<Vec<ModuleSummary>>, String> {
    let list = state.modules.list_modules().await;
    Ok(IpcResponse {
        success: true,
        data: Some(list),
        error: None,
    })
}

#[tauri::command]
pub async fn toggle_module(
    state: State<'_, AppState>,
    module_id: String,
    enable: bool,
) -> Result<IpcResponse<()>, String> {
    let res = if enable {
        state.modules.start_module(&module_id).await
    } else {
        state.modules.stop_module(&module_id).await
    };

    match res {
        Ok(_) => Ok(IpcResponse {
            success: true,
            data: Some(()),
            error: None,
        }),
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "MODULE_LIFECYCLE_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

// ============================================================================
// Credential Commands
// ============================================================================

#[tauri::command]
pub async fn store_credential(
    state: State<'_, AppState>,
    provider_id: String,
    api_key: String,
) -> Result<IpcResponse<()>, String> {
    if let Err(err) = state
        .permissions
        .check("nexora.core", Capability::StorageWrite)
    {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "PERMISSION_DENIED".to_string(),
                message: err.to_string(),
                details: None,
            }),
        });
    }

    if let Err(err) = InputValidator::validate_identifier(&provider_id) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "VALIDATION_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        });
    }

    match CredentialVault::store_secret(&provider_id, &api_key) {
        Ok(_) => {
            let _ = state.audit.record(
                "USER",
                "CREDENTIAL_UPDATE",
                &format!("provider:{}", provider_id),
                "SUCCESS",
                "{}",
            );
            Ok(IpcResponse {
                success: true,
                data: Some(()),
                error: None,
            })
        }
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "WINCRED_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[derive(Serialize, Deserialize)]
pub struct CredentialStatus {
    pub provider_id: String,
    pub has_key: bool,
    pub last_updated_utc: Option<String>,
}

#[tauri::command]
pub async fn check_credential_status(
    _state: State<'_, AppState>,
    provider_id: String,
) -> Result<IpcResponse<CredentialStatus>, String> {
    if let Err(err) = InputValidator::validate_identifier(&provider_id) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "VALIDATION_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        });
    }

    let has_key = CredentialVault::read_secret(&provider_id).is_ok();
    Ok(IpcResponse {
        success: true,
        data: Some(CredentialStatus {
            provider_id,
            has_key,
            last_updated_utc: None,
        }),
        error: None,
    })
}

// ============================================================================
// AI Prompt & Inference Commands
// ============================================================================

#[tauri::command]
pub async fn send_ai_prompt(
    state: State<'_, AppState>,
    prompt: String,
    model: Option<String>,
    conversation_id: Option<String>,
) -> Result<IpcResponse<serde_json::Value>, String> {
    if let Err(err) = state
        .permissions
        .check("nexora.core", Capability::AiInferenceLocal)
    {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "PERMISSION_DENIED".to_string(),
                message: err.to_string(),
                details: None,
            }),
        });
    }

    if let Err(err) = InputValidator::validate_prompt(&prompt) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "INPUT_VALIDATION_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        });
    }

    let conv_id = conversation_id.unwrap_or_else(|| "default-conv".to_string());

    // 1. Persist user prompt in encrypted local SQLite database
    let user_msg_id = format!("usr-{}", uuid::Uuid::new_v4());
    let _ = state.storage.insert_message(&NewMessage {
        message_id: &user_msg_id,
        conversation_id: &conv_id,
        sender_type: "user",
        plaintext_content: &prompt,
        tokens_in: prompt.len() as i64 / 4,
        tokens_out: 0,
        latency_ms: 0,
    });

    // 2. Fetch history and build sliding context window
    let history = state.storage.read_messages(&conv_id).unwrap_or_default();
    let chat_messages: Vec<ChatMessage> = history
        .into_iter()
        .map(|(_, sender, content)| ChatMessage {
            role: sender,
            content,
        })
        .collect();

    let fitted_messages =
        ContextManager::fit_context(&chat_messages, 4096, 512).unwrap_or(chat_messages);

    let request = CompletionRequest {
        model: model.unwrap_or_else(|| "default".to_string()),
        messages: fitted_messages,
        temperature: Some(0.7),
        max_tokens: Some(512),
        stream: false,
    };

    let engine = state.engine.lock().await;
    let offline_only = engine.config().offline_only_mode;
    drop(engine);

    // Get hardware telemetry for dynamic resource routing
    let (ram_free_mb, cpu_pct) = match HardwareWatchdog::snapshot(2, true) {
        Ok(h) => (h.memory.free_mb as usize, h.cpu.usage_pct),
        Err(_) => (4000, 10.0),
    };

    match state
        .orchestrator
        .execute_routed_completion(request, offline_only, true, ram_free_mb, cpu_pct)
        .await
    {
        Ok((resp, decision)) => {
            let ast_msg_id = format!("ast-{}", uuid::Uuid::new_v4());

            // Persist assistant response in encrypted vault
            let _ = state.storage.insert_message(&NewMessage {
                message_id: &ast_msg_id,
                conversation_id: &conv_id,
                sender_type: "assistant",
                plaintext_content: &resp.content,
                tokens_in: resp.prompt_tokens as i64,
                tokens_out: resp.completion_tokens as i64,
                latency_ms: resp.latency_ms as i64,
            });

            let _ = state.audit.record(
                "NEXORA_CORE",
                "AI_INFERENCE",
                &format!(
                    "provider:{}|model:{}",
                    decision.selected_provider_id, resp.model
                ),
                "SUCCESS",
                &format!(
                    "{{\"latency_ms\":{},\"tokens\":{},\"is_local\":{}}}",
                    resp.latency_ms, resp.completion_tokens, decision.is_local
                ),
            );

            let val = serde_json::json!({
                "id": ast_msg_id,
                "conversationId": conv_id,
                "role": "assistant",
                "content": resp.content,
                "timestampUtc": chrono::Utc::now().to_rfc3339(),
                "tokensIn": resp.prompt_tokens,
                "tokensOut": resp.completion_tokens,
                "latencyMs": resp.latency_ms,
                "routing": {
                    "provider": decision.selected_provider_id,
                    "model": decision.model,
                    "reason": decision.reason,
                    "isLocal": decision.is_local,
                    "privacyEnforced": decision.privacy_enforced
                }
            });

            Ok(IpcResponse {
                success: true,
                data: Some(val),
                error: None,
            })
        }
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "INFERENCE_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

// ============================================================================
// Conversation Management Commands
// ============================================================================

#[tauri::command]
pub async fn list_conversations(
    state: State<'_, AppState>,
) -> Result<IpcResponse<Vec<ConversationSummary>>, String> {
    match state.storage.list_conversations() {
        Ok(list) => Ok(IpcResponse {
            success: true,
            data: Some(list),
            error: None,
        }),
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "DATABASE_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn create_conversation(
    state: State<'_, AppState>,
    title: String,
    model: Option<String>,
) -> Result<IpcResponse<String>, String> {
    let conv_id = format!("conv-{}", uuid::Uuid::new_v4());
    let model_name = model.unwrap_or_else(|| "SmolLM2-1.7B-Instruct-Q4".to_string());

    match state
        .storage
        .create_conversation(&conv_id, &title, None, &model_name)
    {
        Ok(_) => Ok(IpcResponse {
            success: true,
            data: Some(conv_id),
            error: None,
        }),
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "CONVERSATION_CREATE_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn delete_conversation(
    state: State<'_, AppState>,
    conversation_id: String,
) -> Result<IpcResponse<()>, String> {
    match state.storage.delete_conversation(&conversation_id) {
        Ok(_) => Ok(IpcResponse {
            success: true,
            data: Some(()),
            error: None,
        }),
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "DELETE_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn rename_conversation(
    state: State<'_, AppState>,
    conversation_id: String,
    new_title: String,
) -> Result<IpcResponse<()>, String> {
    match state
        .storage
        .rename_conversation(&conversation_id, &new_title)
    {
        Ok(_) => Ok(IpcResponse {
            success: true,
            data: Some(()),
            error: None,
        }),
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "RENAME_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn get_conversation_messages(
    state: State<'_, AppState>,
    conversation_id: String,
) -> Result<IpcResponse<Vec<serde_json::Value>>, String> {
    match state.storage.read_messages_detailed(&conversation_id) {
        Ok(msgs) => {
            let list = msgs
                .into_iter()
                .map(|(id, sender, content, time)| {
                    serde_json::json!({
                        "id": id,
                        "conversationId": conversation_id,
                        "role": sender,
                        "content": content,
                        "timestampUtc": time,
                    })
                })
                .collect();
            Ok(IpcResponse {
                success: true,
                data: Some(list),
                error: None,
            })
        }
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "READ_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn export_conversation(
    state: State<'_, AppState>,
    conversation_id: String,
    format: String,
) -> Result<IpcResponse<String>, String> {
    let msgs = state
        .storage
        .read_messages_detailed(&conversation_id)
        .unwrap_or_default();
    let export_fmt = if format.to_lowercase() == "json" {
        ExportFormat::Json
    } else {
        ExportFormat::Markdown
    };

    let exported = ContextManager::export_conversation(&conversation_id, &msgs, export_fmt);
    Ok(IpcResponse {
        success: true,
        data: Some(exported),
        error: None,
    })
}

// ============================================================================
// Model Manager Commands
// ============================================================================

#[tauri::command]
pub async fn list_models(
    state: State<'_, AppState>,
) -> Result<IpcResponse<Vec<ModelMetadata>>, String> {
    let list = state.orchestrator.model_manager().list_models().await;
    Ok(IpcResponse {
        success: true,
        data: Some(list),
        error: None,
    })
}

#[tauri::command]
pub async fn set_active_model(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<IpcResponse<()>, String> {
    let model = match state
        .orchestrator
        .model_manager()
        .get_model(&model_id)
        .await
    {
        Some(m) => m,
        None => {
            return Ok(IpcResponse {
                success: false,
                data: None,
                error: Some(IpcError {
                    code: "MODEL_NOT_FOUND".to_string(),
                    message: format!("Model '{}' not found in catalogue", model_id),
                    details: None,
                }),
            });
        }
    };

    if !model.is_installed {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "MODEL_NOT_INSTALLED".to_string(),
                message: format!("Cannot activate model '{}': It is not installed.", model_id),
                details: None,
            }),
        });
    }

    // Hardware-Aware Model Admission Validation
    let rm = state.orchestrator.resource_manager();
    let estimated_ram_mb = model.ram_required_mb;
    if let Err(err) = rm.validate_admission(estimated_ram_mb) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "RESOURCE_ADMISSION_REJECTED".to_string(),
                message: err.to_string(),
                details: None,
            }),
        });
    }

    match state
        .orchestrator
        .model_manager()
        .set_active_model(&model_id)
        .await
    {
        Ok(_) => {
            rm.record_model_loaded(estimated_ram_mb);
            Ok(IpcResponse {
                success: true,
                data: Some(()),
                error: None,
            })
        }
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "MODEL_ACTIVATION_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn remove_model(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<IpcResponse<()>, String> {
    match state
        .orchestrator
        .model_manager()
        .remove_model(&model_id)
        .await
    {
        Ok(_) => Ok(IpcResponse {
            success: true,
            data: Some(()),
            error: None,
        }),
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "MODEL_REMOVAL_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn get_storage_usage(
    state: State<'_, AppState>,
) -> Result<IpcResponse<StorageUsageReport>, String> {
    let usage = state.orchestrator.model_manager().get_storage_usage().await;
    Ok(IpcResponse {
        success: true,
        data: Some(usage),
        error: None,
    })
}

// ============================================================================
// Routing & Resource Commands
// ============================================================================

#[tauri::command]
pub async fn get_routing_mode(state: State<'_, AppState>) -> Result<IpcResponse<String>, String> {
    let mode = state.orchestrator.get_routing_mode().await;
    let s = match mode {
        RoutingMode::LocalOnly => "local_only",
        RoutingMode::CloudOnly => "cloud_only",
        RoutingMode::AutoHybrid => "auto_hybrid",
    };
    Ok(IpcResponse {
        success: true,
        data: Some(s.to_string()),
        error: None,
    })
}

#[tauri::command]
pub async fn set_routing_mode(
    state: State<'_, AppState>,
    mode: String,
) -> Result<IpcResponse<()>, String> {
    let routing = match mode.to_lowercase().as_str() {
        "local_only" => RoutingMode::LocalOnly,
        "cloud_only" => RoutingMode::CloudOnly,
        _ => RoutingMode::AutoHybrid,
    };
    state.orchestrator.set_routing_mode(routing).await;
    Ok(IpcResponse {
        success: true,
        data: Some(()),
        error: None,
    })
}

#[tauri::command]
pub async fn check_providers_health(
    state: State<'_, AppState>,
) -> Result<IpcResponse<Vec<ProviderHealth>>, String> {
    let healths = state.orchestrator.check_all_providers().await;
    Ok(IpcResponse {
        success: true,
        data: Some(healths),
        error: None,
    })
}

#[tauri::command]
pub async fn get_resource_snapshot(
    state: State<'_, AppState>,
) -> Result<IpcResponse<ResourceSnapshot>, String> {
    let (total_ram_mb, available_ram_mb, cpu_cores) = match HardwareWatchdog::snapshot(2, true) {
        Ok(h) => (
            h.memory.total_mb as usize,
            h.memory.free_mb as usize,
            h.cpu.core_count,
        ),
        Err(_) => (12288, 8000, 4),
    };

    let rm = state.orchestrator.resource_manager();
    let idle_secs = rm.idle_seconds().await;

    let snap = ResourceSnapshot {
        total_system_ram_mb: total_ram_mb,
        available_ram_mb,
        memory_ceiling_mb: rm.get_memory_ceiling(),
        estimated_model_ram_mb: 850,
        cpu_cores,
        active_inference_threads: rm.get_recommended_threads(),
        idle_seconds: idle_secs,
        is_model_loaded: state.sidecar.is_running(),
    };

    Ok(IpcResponse {
        success: true,
        data: Some(snap),
        error: None,
    })
}

#[tauri::command]
pub async fn start_local_sidecar(state: State<'_, AppState>) -> Result<IpcResponse<()>, String> {
    let (ram_free_mb, _) = match HardwareWatchdog::snapshot(2, true) {
        Ok(h) => (h.memory.free_mb as usize, h.cpu.usage_pct),
        Err(_) => (4000, 10.0),
    };

    if ram_free_mb < 1500 {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "INSUFFICIENT_MEMORY".to_string(),
                message: format!(
                    "Cannot start local AI sidecar: Only {} MB available RAM. A minimum of 1,500 MB free RAM is required for system stability.",
                    ram_free_mb
                ),
                details: None,
            }),
        });
    }

    match state.sidecar.start().await {
        Ok(_) => Ok(IpcResponse {
            success: true,
            data: Some(()),
            error: None,
        }),
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "SIDECAR_START_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn stop_local_sidecar(state: State<'_, AppState>) -> Result<IpcResponse<()>, String> {
    let _ = state.orchestrator.local_provider().unload_model().await;
    state
        .orchestrator
        .resource_manager()
        .record_model_unloaded();
    match state.sidecar.stop().await {
        Ok(_) => Ok(IpcResponse {
            success: true,
            data: Some(()),
            error: None,
        }),
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "SIDECAR_STOP_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

// ============================================================================
// Voice & Audio Commands (Phase 3.2)
// ============================================================================

#[tauri::command]
pub async fn voice_start_capture(
    state: State<'_, AppState>,
    device_name: Option<String>,
) -> Result<IpcResponse<VoiceStatus>, String> {
    if let Err(err) = state
        .permissions
        .check("nexora.desktop", Capability::VoiceAudioIo)
    {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "PERMISSION_DENIED".to_string(),
                message: err.to_string(),
                details: None,
            }),
        });
    }

    match state.voice_manager.start_capture(device_name.clone()).await {
        Ok(_) => {
            let status = state.voice_manager.status().await;
            let _ = state.audit.record(
                "DESKTOP_UI",
                "VOICE_START_CAPTURE",
                &status.device_name,
                "SUCCESS",
                "{}",
            );
            Ok(IpcResponse {
                success: true,
                data: Some(status),
                error: None,
            })
        }
        Err(err) => {
            let _ = state.audit.record(
                "DESKTOP_UI",
                "VOICE_START_CAPTURE",
                device_name.as_deref().unwrap_or("default"),
                "FAILURE",
                &format!("{{\"error\":\"{}\"}}", err),
            );
            Ok(IpcResponse {
                success: false,
                data: None,
                error: Some(IpcError {
                    code: "VOICE_CAPTURE_ERROR".to_string(),
                    message: err.to_string(),
                    details: None,
                }),
            })
        }
    }
}

#[tauri::command]
pub async fn voice_stop_capture(
    state: State<'_, AppState>,
) -> Result<IpcResponse<VoiceStatus>, String> {
    if let Err(err) = state
        .permissions
        .check("nexora.desktop", Capability::VoiceAudioIo)
    {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "PERMISSION_DENIED".to_string(),
                message: err.to_string(),
                details: None,
            }),
        });
    }

    match state.voice_manager.stop_capture().await {
        Ok(_) => {
            let status = state.voice_manager.status().await;
            let _ = state.audit.record(
                "DESKTOP_UI",
                "VOICE_STOP_CAPTURE",
                &status.device_name,
                "SUCCESS",
                "{}",
            );
            Ok(IpcResponse {
                success: true,
                data: Some(status),
                error: None,
            })
        }
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "VOICE_STOP_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn voice_get_status(
    state: State<'_, AppState>,
) -> Result<IpcResponse<VoiceStatus>, String> {
    let status = state.voice_manager.status().await;
    Ok(IpcResponse {
        success: true,
        data: Some(status),
        error: None,
    })
}

#[tauri::command]
pub async fn voice_list_devices(
    state: State<'_, AppState>,
) -> Result<IpcResponse<Vec<AudioDeviceInfo>>, String> {
    let devices = state.voice_manager.list_devices();
    Ok(IpcResponse {
        success: true,
        data: Some(devices),
        error: None,
    })
}

#[tauri::command]
pub async fn voice_update_config(
    state: State<'_, AppState>,
    rnnoise_enabled: Option<bool>,
    vad_sensitivity: Option<f32>,
) -> Result<IpcResponse<VoiceConfig>, String> {
    if let Some(enabled) = rnnoise_enabled {
        state.voice_manager.set_rnnoise_enabled(enabled).await;
    }
    if let Some(sens) = vad_sensitivity {
        state.voice_manager.set_vad_sensitivity(sens).await;
    }
    let config = state.voice_manager.config().await;
    Ok(IpcResponse {
        success: true,
        data: Some(config),
        error: None,
    })
}

// ============================================================================
// Offline Speech-to-Text (STT) Commands (Phase 3.3)
// ============================================================================

fn check_stt_permissions<T>(state: &State<'_, AppState>) -> Result<(), IpcResponse<T>> {
    if let Err(err) = state
        .permissions
        .check("nexora.desktop", Capability::VoiceAudioIo)
    {
        return Err(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "PERMISSION_DENIED".to_string(),
                message: err.to_string(),
                details: None,
            }),
        });
    }
    if let Err(err) = state
        .permissions
        .check("nexora.desktop", Capability::AiInferenceLocal)
    {
        return Err(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "PERMISSION_DENIED".to_string(),
                message: err.to_string(),
                details: None,
            }),
        });
    }
    Ok(())
}

#[tauri::command]
pub async fn stt_list_models(
    state: State<'_, AppState>,
) -> Result<IpcResponse<Vec<SttModelMetadata>>, String> {
    let models = state.stt_manager.model_manager().list_models().await;
    Ok(IpcResponse {
        success: true,
        data: Some(models),
        error: None,
    })
}

#[tauri::command]
pub async fn stt_get_status(state: State<'_, AppState>) -> Result<IpcResponse<SttStatus>, String> {
    let status = state.stt_manager.status().await;
    Ok(IpcResponse {
        success: true,
        data: Some(status),
        error: None,
    })
}

#[tauri::command]
pub async fn stt_load_model(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<IpcResponse<SttStatus>, String> {
    if let Err(resp) = check_stt_permissions(&state) {
        return Ok(resp);
    }

    match state.stt_manager.load_model(&model_id).await {
        Ok(status) => {
            let _ = state.audit.record(
                "DESKTOP_UI",
                "STT_MODEL_LOAD",
                &model_id,
                "SUCCESS",
                &format!("{{\"threads\":{}}}", status.threads),
            );
            Ok(IpcResponse {
                success: true,
                data: Some(status),
                error: None,
            })
        }
        Err(err) => {
            let _ = state.audit.record(
                "DESKTOP_UI",
                "STT_MODEL_LOAD",
                &model_id,
                "FAILURE",
                &format!("{{\"error\":\"{}\"}}", err),
            );
            Ok(IpcResponse {
                success: false,
                data: None,
                error: Some(IpcError {
                    code: "STT_LOAD_ERROR".to_string(),
                    message: err.to_string(),
                    details: None,
                }),
            })
        }
    }
}

#[tauri::command]
pub async fn stt_unload_model(
    state: State<'_, AppState>,
) -> Result<IpcResponse<SttStatus>, String> {
    if let Err(resp) = check_stt_permissions(&state) {
        return Ok(resp);
    }

    match state.stt_manager.unload_model().await {
        Ok(status) => {
            let _ = state
                .audit
                .record("DESKTOP_UI", "STT_MODEL_UNLOAD", "stt", "SUCCESS", "{}");
            Ok(IpcResponse {
                success: true,
                data: Some(status),
                error: None,
            })
        }
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "STT_UNLOAD_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn stt_download_model(
    state: State<'_, AppState>,
    app_handle: tauri::AppHandle,
    model_id: String,
) -> Result<IpcResponse<String>, String> {
    if let Err(resp) = check_stt_permissions(&state) {
        return Ok(resp);
    }

    let offline_only = {
        let engine = state.engine.lock().await;
        engine.config().offline_only_mode
    };

    let (tx, mut rx) = tokio::sync::mpsc::channel::<SttDownloadProgress>(32);
    let emit_handle = app_handle.clone();
    tokio::spawn(async move {
        while let Some(progress) = rx.recv().await {
            let _ = emit_handle.emit("stt-download-progress", progress);
        }
    });

    match state
        .stt_manager
        .model_manager()
        .download_model(&model_id, offline_only, Some(tx))
        .await
    {
        Ok(path) => {
            let _ = state.audit.record(
                "DESKTOP_UI",
                "STT_MODEL_DOWNLOAD",
                &model_id,
                "SUCCESS",
                "{}",
            );
            Ok(IpcResponse {
                success: true,
                data: Some(path.to_string_lossy().to_string()),
                error: None,
            })
        }
        Err(err) => {
            let _ = state.audit.record(
                "DESKTOP_UI",
                "STT_MODEL_DOWNLOAD",
                &model_id,
                "FAILURE",
                &format!("{{\"error\":\"{}\"}}", err),
            );
            Ok(IpcResponse {
                success: false,
                data: None,
                error: Some(IpcError {
                    code: "STT_DOWNLOAD_ERROR".to_string(),
                    message: err.to_string(),
                    details: None,
                }),
            })
        }
    }
}

#[tauri::command]
pub async fn stt_cancel_download(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<IpcResponse<()>, String> {
    match state
        .stt_manager
        .model_manager()
        .cancel_download(&model_id)
        .await
    {
        Ok(_) => Ok(IpcResponse {
            success: true,
            data: Some(()),
            error: None,
        }),
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "STT_DOWNLOAD_CANCEL_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn stt_get_download_progress(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<IpcResponse<Option<SttDownloadProgress>>, String> {
    let progress = state
        .stt_manager
        .model_manager()
        .get_download_progress(&model_id)
        .await;
    Ok(IpcResponse {
        success: true,
        data: Some(progress),
        error: None,
    })
}

#[tauri::command]
pub async fn stt_remove_model(
    state: State<'_, AppState>,
    model_id: String,
) -> Result<IpcResponse<()>, String> {
    if let Err(resp) = check_stt_permissions(&state) {
        return Ok(resp);
    }

    let active_id = state
        .stt_manager
        .model_manager()
        .get_active_model_id()
        .await;
    if active_id.as_deref() == Some(model_id.as_str()) {
        let _ = state.stt_manager.unload_model().await;
    }

    match state
        .stt_manager
        .model_manager()
        .remove_model(&model_id)
        .await
    {
        Ok(_) => {
            let _ =
                state
                    .audit
                    .record("DESKTOP_UI", "STT_MODEL_REMOVE", &model_id, "SUCCESS", "{}");
            Ok(IpcResponse {
                success: true,
                data: Some(()),
                error: None,
            })
        }
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "STT_REMOVE_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn stt_update_config(
    state: State<'_, AppState>,
    language: Option<String>,
    model_id: Option<String>,
    suppress_non_speech: Option<bool>,
    max_threads: Option<usize>,
) -> Result<IpcResponse<SttConfig>, String> {
    let lang = language.map(|l| SttLanguage::from_str_lossy(&l));
    let cfg = state
        .stt_manager
        .update_config(lang, model_id, suppress_non_speech, max_threads)
        .await;
    Ok(IpcResponse {
        success: true,
        data: Some(cfg),
        error: None,
    })
}

#[tauri::command]
pub async fn stt_transcribe_last_utterance(
    state: State<'_, AppState>,
) -> Result<IpcResponse<SttTranscriptionResult>, String> {
    if let Err(resp) = check_stt_permissions(&state) {
        return Ok(resp);
    }

    let samples = match state.voice_manager.get_last_utterance().await {
        Some(s) if !s.is_empty() => s,
        _ => {
            return Ok(IpcResponse {
                success: false,
                data: None,
                error: Some(IpcError {
                    code: "NO_UTTERANCE_AVAILABLE".to_string(),
                    message: "No finalized speech segment available to transcribe.".to_string(),
                    details: None,
                }),
            });
        }
    };

    let utt = AudioUtterance::from_canonical_pcm(samples);
    match state.stt_manager.transcribe_utterance(&utt).await {
        Ok(res) => {
            // Privacy guarantee: log only telemetry counts/timing, never raw transcript text
            let _ = state.audit.record(
                "DESKTOP_UI",
                "STT_TRANSCRIPTION",
                &res.model_id,
                "SUCCESS",
                &format!(
                    "{{\"duration_ms\":{},\"inference_ms\":{},\"is_local\":true}}",
                    res.duration_ms, res.inference_ms
                ),
            );
            Ok(IpcResponse {
                success: true,
                data: Some(res),
                error: None,
            })
        }
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "STT_TRANSCRIBE_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn stt_cancel_transcription(
    state: State<'_, AppState>,
) -> Result<IpcResponse<bool>, String> {
    let cancelled = state.stt_manager.cancel_transcription().await;
    Ok(IpcResponse {
        success: true,
        data: Some(cancelled),
        error: None,
    })
}

// ============================================================================
// Offline Text-to-Speech (TTS) Commands (Phase 3.4)
// ============================================================================

fn check_tts_permissions<T>(state: &State<'_, AppState>) -> Result<(), IpcResponse<T>> {
    if let Err(err) = state
        .permissions
        .check("nexora.desktop", Capability::VoiceAudioIo)
    {
        return Err(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "PERMISSION_DENIED".to_string(),
                message: err.to_string(),
                details: None,
            }),
        });
    }
    Ok(())
}

#[tauri::command]
pub async fn tts_list_voices(
    state: State<'_, AppState>,
) -> Result<IpcResponse<Vec<TtsVoiceInfo>>, String> {
    if let Err(resp) = check_tts_permissions(&state) {
        return Ok(resp);
    }

    match state.tts_manager.list_voices().await {
        Ok(voices) => Ok(IpcResponse {
            success: true,
            data: Some(voices),
            error: None,
        }),
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "TTS_VOICE_LIST_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn tts_get_status(state: State<'_, AppState>) -> Result<IpcResponse<TtsStatus>, String> {
    let status = state.tts_manager.get_status().await;
    Ok(IpcResponse {
        success: true,
        data: Some(status),
        error: None,
    })
}

#[tauri::command]
pub async fn tts_speak(
    state: State<'_, AppState>,
    text: String,
    voice_id: Option<String>,
    language: Option<String>,
    interrupt: Option<bool>,
) -> Result<IpcResponse<TtsSpeakAccepted>, String> {
    if let Err(resp) = check_tts_permissions(&state) {
        return Ok(resp);
    }

    let char_count = text.trim().chars().count();
    let req = TtsSpeakRequest {
        text,
        voice_id,
        language: language.as_deref().map(TtsLanguage::from_str_lossy),
        interrupt: interrupt.unwrap_or(false),
    };

    match state.conversation_manager.speak(req).await {
        Ok(accepted) => {
            // Privacy guarantee: record only non-sensitive metadata (char count, resolved voice, language)
            let _ = state.audit.record(
                "DESKTOP_UI",
                "TTS_SPEAK",
                &accepted.resolved_voice_id,
                "SUCCESS",
                &format!(
                    "{{\"chars\":{},\"language\":\"{}\",\"queue_pos\":{},\"is_local\":true}}",
                    char_count, accepted.resolved_language, accepted.queue_position
                ),
            );
            Ok(IpcResponse {
                success: true,
                data: Some(accepted),
                error: None,
            })
        }
        Err(err) => {
            let _ = state.audit.record(
                "DESKTOP_UI",
                "TTS_SPEAK",
                "tts_local",
                "FAILURE",
                &format!("{{\"error\":\"{}\"}}", err),
            );
            Ok(IpcResponse {
                success: false,
                data: None,
                error: Some(IpcError {
                    code: "TTS_SPEAK_ERROR".to_string(),
                    message: err.to_string(),
                    details: None,
                }),
            })
        }
    }
}

#[tauri::command]
pub async fn tts_stop(state: State<'_, AppState>) -> Result<IpcResponse<TtsStatus>, String> {
    if let Err(resp) = check_tts_permissions(&state) {
        return Ok(resp);
    }

    if let Err(err) = state.tts_manager.stop().await {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "TTS_STOP_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        });
    }

    let status = state.tts_manager.get_status().await;
    Ok(IpcResponse {
        success: true,
        data: Some(status),
        error: None,
    })
}

#[tauri::command]
pub async fn tts_pause(state: State<'_, AppState>) -> Result<IpcResponse<TtsStatus>, String> {
    if let Err(resp) = check_tts_permissions(&state) {
        return Ok(resp);
    }

    if let Err(err) = state.tts_manager.pause().await {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "TTS_PAUSE_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        });
    }

    let status = state.tts_manager.get_status().await;
    Ok(IpcResponse {
        success: true,
        data: Some(status),
        error: None,
    })
}

#[tauri::command]
pub async fn tts_resume(state: State<'_, AppState>) -> Result<IpcResponse<TtsStatus>, String> {
    if let Err(resp) = check_tts_permissions(&state) {
        return Ok(resp);
    }

    if let Err(err) = state.tts_manager.resume().await {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "TTS_RESUME_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        });
    }

    let status = state.tts_manager.get_status().await;
    Ok(IpcResponse {
        success: true,
        data: Some(status),
        error: None,
    })
}

#[tauri::command]
pub async fn tts_clear_queue(state: State<'_, AppState>) -> Result<IpcResponse<usize>, String> {
    if let Err(resp) = check_tts_permissions(&state) {
        return Ok(resp);
    }

    let cleared = state.tts_manager.clear_queue().await;
    Ok(IpcResponse {
        success: true,
        data: Some(cleared),
        error: None,
    })
}

#[tauri::command]
pub async fn tts_update_config(
    state: State<'_, AppState>,
    enabled: Option<bool>,
    voice_id: Option<String>,
    clear_voice_override: Option<bool>,
    language: Option<String>,
    rate: Option<i32>,
    volume: Option<u16>,
) -> Result<IpcResponse<TtsConfig>, String> {
    if let Err(resp) = check_tts_permissions(&state) {
        return Ok(resp);
    }

    let mut cfg = state.tts_manager.get_status().await.config;
    if let Some(en) = enabled {
        cfg.enabled = en;
    }
    if clear_voice_override.unwrap_or(false) {
        cfg.voice_id = None;
    } else if let Some(vid) = voice_id {
        let trimmed = vid.trim();
        cfg.voice_id = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    if let Some(lang) = language {
        cfg.language = TtsLanguage::from_str_lossy(&lang);
    }
    if let Some(r) = rate {
        cfg.rate = r;
    }
    if let Some(v) = volume {
        cfg.volume = v;
    }

    match state.tts_manager.update_config(cfg).await {
        Ok(saved) => {
            let _ = state.audit.record(
                "DESKTOP_UI",
                "TTS_CONFIG_UPDATE",
                "tts_local",
                "SUCCESS",
                &format!(
                    "{{\"enabled\":{},\"language\":\"{}\",\"rate\":{},\"volume\":{}}}",
                    saved.enabled,
                    saved.language.as_code(),
                    saved.rate,
                    saved.volume
                ),
            );
            Ok(IpcResponse {
                success: true,
                data: Some(saved),
                error: None,
            })
        }
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "TTS_CONFIG_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

// ============================================================================
// Voice Conversation & Barge-In Commands (Phase 3.5)
// ============================================================================

#[tauri::command]
pub async fn conversation_start(
    state: State<'_, AppState>,
    device_name: Option<String>,
) -> Result<IpcResponse<ConversationStatus>, String> {
    if let Err(resp) = check_tts_permissions(&state) {
        return Ok(resp);
    }

    match state
        .conversation_manager
        .start_conversation(device_name)
        .await
    {
        Ok(status) => {
            let _ = state.audit.record(
                "DESKTOP_UI",
                "CONVERSATION_START",
                "voice_conversation",
                "SUCCESS",
                "{}",
            );
            Ok(IpcResponse {
                success: true,
                data: Some(status),
                error: None,
            })
        }
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "CONVERSATION_START_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn conversation_stop(
    state: State<'_, AppState>,
) -> Result<IpcResponse<ConversationStatus>, String> {
    if let Err(resp) = check_tts_permissions(&state) {
        return Ok(resp);
    }

    match state.conversation_manager.stop_conversation().await {
        Ok(status) => {
            let _ = state.audit.record(
                "DESKTOP_UI",
                "CONVERSATION_STOP",
                "voice_conversation",
                "SUCCESS",
                "{}",
            );
            Ok(IpcResponse {
                success: true,
                data: Some(status),
                error: None,
            })
        }
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "CONVERSATION_STOP_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn conversation_get_status(
    state: State<'_, AppState>,
) -> Result<IpcResponse<ConversationStatus>, String> {
    let status = state.conversation_manager.status().await;
    Ok(IpcResponse {
        success: true,
        data: Some(status),
        error: None,
    })
}

#[tauri::command]
pub async fn conversation_interrupt(
    state: State<'_, AppState>,
) -> Result<IpcResponse<ConversationStatus>, String> {
    if let Err(resp) = check_tts_permissions(&state) {
        return Ok(resp);
    }

    match state.conversation_manager.interrupt_now().await {
        Ok(status) => {
            let _ = state.audit.record(
                "DESKTOP_UI",
                "CONVERSATION_INTERRUPT",
                "voice_conversation",
                "SUCCESS",
                &format!(
                    "{{\"cancel_ms\":{}}}",
                    status.last_interruption_latency_ms.unwrap_or(0)
                ),
            );
            Ok(IpcResponse {
                success: true,
                data: Some(status),
                error: None,
            })
        }
        Err(err) => Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(IpcError {
                code: "CONVERSATION_INTERRUPT_ERROR".to_string(),
                message: err.to_string(),
                details: None,
            }),
        }),
    }
}

#[tauri::command]
pub async fn conversation_update_barge_in_config(
    state: State<'_, AppState>,
    enabled: Option<bool>,
    sensitivity: Option<f32>,
    environment_mode: Option<String>,
    echo_tail_suppression_ms: Option<u64>,
) -> Result<IpcResponse<ConversationStatus>, String> {
    if let Err(resp) = check_tts_permissions(&state) {
        return Ok(resp);
    }

    let mut cfg: BargeInConfig = state.voice_manager.barge_in_config();
    if let Some(en) = enabled {
        cfg.enabled = en;
    }
    if let Some(s) = sensitivity {
        cfg.sensitivity = s;
    }
    if let Some(mode) = environment_mode {
        cfg.environment_mode = match mode.trim().to_lowercase().as_str() {
            "speaker" => BargeInEnvironmentMode::Speaker,
            _ => BargeInEnvironmentMode::Headset,
        };
    }
    if let Some(tail) = echo_tail_suppression_ms {
        cfg.echo_tail_suppression_ms = tail;
    }

    let status = state.conversation_manager.update_barge_in_config(cfg).await;
    Ok(IpcResponse {
        success: true,
        data: Some(status),
        error: None,
    })
}

#[tauri::command]
pub async fn conversation_clear_error(
    state: State<'_, AppState>,
) -> Result<IpcResponse<ConversationStatus>, String> {
    let status = state.conversation_manager.clear_error().await;
    Ok(IpcResponse {
        success: true,
        data: Some(status),
        error: None,
    })
}
