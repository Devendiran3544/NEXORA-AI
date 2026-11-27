use nexora_ai::{
    AiOrchestrator, ContextManager, ExportFormat, ModelMetadata, ProviderHealth, ResourceSnapshot,
    RoutingMode, SidecarProcessManager, StorageUsageReport, StreamChunk,
};
use nexora_assistant::{
    collect_windows_system_overview, control_master_volume, curated_app_catalog,
    launch_resolved_app, open_verified_local_path, resolve_curated_app, search_approved_files,
    search_local_knowledge, summarize_approved_document, validate_path_in_approved_roots,
    AppCatalogEntry, AssistantCoordinator, DocumentSummaryResult, FileSearchMatch,
    KnowledgeSearchResult, PendingConfirmation, VolumeOperation, VolumeState,
    WindowsSystemOverview,
};
use nexora_core::{AppConfig, CoreEngine, HardwareWatchdog, SystemHealth};
use nexora_modules::{ModuleRegistry, ModuleSummary};
use nexora_security::{AuditLogger, Capability, CredentialVault, InputValidator, PermissionGuard};
use nexora_storage::{
    ApprovedRoot, AssistantActionRecord, AssistantTask, ConversationSummary, MemoryEntry,
    StorageEngine,
};
use nexora_voice::{
    AudioDeviceInfo, AudioUtterance, BargeInConfig, BargeInEnvironmentMode, ConversationManager,
    ConversationStatus, SttConfig, SttDownloadProgress, SttLanguage, SttManager, SttModelMetadata,
    SttStatus, SttTranscriptionResult, TtsConfig, TtsLanguage, TtsManager, TtsSpeakAccepted,
    TtsSpeakRequest, TtsStatus, TtsVoiceInfo, VoiceConfig, VoiceManager, VoiceStatus,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::{Emitter, State};
use tokio::sync::{mpsc, watch, Mutex};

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
    pub engine: Arc<Mutex<CoreEngine>>,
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
    pub assistant: Arc<AssistantCoordinator>,
    pub ai_cancel_tx: Arc<Mutex<Option<watch::Sender<bool>>>>,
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
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    prompt: String,
    model: Option<String>,
    conversation_id: Option<String>,
) -> Result<IpcResponse<serde_json::Value>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::AiInferenceLocal) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }

    if let Err(err) = InputValidator::validate_prompt(&prompt) {
        return Ok(ipc_err("INPUT_VALIDATION_ERROR", err.to_string()));
    }

    let conv_id = conversation_id
        .clone()
        .unwrap_or_else(|| "default-conv".to_string());
    state
        .conversation_manager
        .set_active_conversation_id(Some(conv_id.clone()))
        .await;

    let (cancel_tx, cancel_rx) = watch::channel(false);
    {
        let mut active = state.ai_cancel_tx.lock().await;
        if let Some(prev) = active.take() {
            let _ = prev.send(true);
        }
        *active = Some(cancel_tx);
    }

    let (stream_tx, mut stream_rx) = mpsc::channel::<StreamChunk>(64);
    let stream_app = app.clone();
    let stream_conv = conv_id.clone();
    let stream_task = tokio::spawn(async move {
        while let Some(chunk) = stream_rx.recv().await {
            let _ = stream_app.emit(
                "ai-stream-chunk",
                serde_json::json!({
                    "conversationId": stream_conv,
                    "chunkId": chunk.chunk_id,
                    "delta": chunk.delta,
                    "isFinal": chunk.is_final,
                    "finishReason": chunk.finish_reason,
                }),
            );
        }
    });

    let res = state
        .assistant
        .execute_turn(
            &prompt,
            model.as_deref(),
            Some(&conv_id),
            "chat",
            Some(stream_tx),
            Some(cancel_rx),
        )
        .await;

    {
        let mut active = state.ai_cancel_tx.lock().await;
        *active = None;
    }
    let _ = stream_task.await;

    match res {
        Ok(turn) => {
            let routing_json = turn.routing.as_ref().map(|r| {
                serde_json::json!({
                    "provider": r.selected_provider_id,
                    "model": r.model,
                    "reason": r.reason,
                    "isLocal": r.is_local,
                    "privacyEnforced": r.privacy_enforced
                })
            });

            let val = serde_json::json!({
                "id": turn.assistant_message_id,
                "userMessageId": turn.user_message_id,
                "conversationId": turn.conversation_id,
                "role": turn.role,
                "content": turn.content,
                "spokenSummary": turn.spoken_summary,
                "timestampUtc": turn.timestamp_utc,
                "tokensIn": turn.tokens_in,
                "tokensOut": turn.tokens_out,
                "latencyMs": turn.latency_ms,
                "intent": turn.intent,
                "actionExecuted": turn.action_executed,
                "pendingConfirmation": turn.pending_confirmation,
                "routing": routing_json
            });

            Ok(IpcResponse {
                success: true,
                data: Some(val),
                error: None,
            })
        }
        Err(err) => Ok(ipc_err("INFERENCE_ERROR", err.to_string())),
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
            if state.sidecar.is_running()
                || state.orchestrator.local_provider().is_worker_alive().await
            {
                let threads = state
                    .engine
                    .lock()
                    .await
                    .config()
                    .max_cpu_inference_threads
                    .clamp(1, 3);
                let path = model.installed_path.unwrap_or_default();
                if let Err(err) = state
                    .orchestrator
                    .local_provider()
                    .load_model(&model.id, &path, threads, 2048)
                    .await
                {
                    return Ok(ipc_err("SIDECAR_MODEL_LOAD_ERROR", err.to_string()));
                }
            }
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

pub async fn ensure_active_model_loaded_in_sidecar(
    engine: &Mutex<CoreEngine>,
    orchestrator: &AiOrchestrator,
    sidecar: &SidecarProcessManager,
) -> Result<(), String> {
    if !sidecar.is_running() && !orchestrator.local_provider().is_worker_alive().await {
        return Err("Local AI sidecar is not running".to_string());
    }

    let mm = orchestrator.model_manager();
    mm.scan_installed_models();
    let models = mm.list_models().await;
    let active_id = mm.get_active_model_id().await;

    let selected = models
        .iter()
        .find(|m| m.id == active_id && m.is_installed)
        .or_else(|| {
            models
                .iter()
                .find(|m| m.id == "qwen-2.5-1.5b-instruct" && m.is_installed)
        })
        .or_else(|| models.iter().find(|m| m.is_installed))
        .cloned();

    let Some(model) = selected else {
        return Ok(());
    };

    if model.id != active_id {
        let _ = mm.set_active_model(&model.id).await;
    }

    let path = model.installed_path.unwrap_or_default();
    if path.is_empty() {
        return Ok(());
    }

    let rm = orchestrator.resource_manager();
    rm.validate_admission(model.ram_required_mb)
        .map_err(|e| e.to_string())?;
    let threads = engine
        .lock()
        .await
        .config()
        .max_cpu_inference_threads
        .clamp(1, 3);

    orchestrator
        .local_provider()
        .load_model(&model.id, &path, threads, 2048)
        .await
        .map_err(|e| e.to_string())?;
    rm.record_model_loaded(model.ram_required_mb);
    Ok(())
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
        Ok(_) => {
            if let Err(err) = ensure_active_model_loaded_in_sidecar(
                &state.engine,
                &state.orchestrator,
                &state.sidecar,
            )
            .await
            {
                tracing::warn!("Sidecar started, deferred local model load: {}", err);
            }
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

    // Automatically warm-load an installed offline Whisper model on first voice session
    let stt_st = state.stt_manager.status().await;
    if matches!(stt_st.state, nexora_voice::SttState::Unloaded) {
        let installed = state.stt_manager.model_manager().list_models().await;
        let preferred = installed
            .iter()
            .find(|m| m.id == "whisper-base-q5_1" && m.is_installed && m.is_valid)
            .or_else(|| {
                installed
                    .iter()
                    .find(|m| m.id == "whisper-tiny-q5_1" && m.is_installed && m.is_valid)
            })
            .or_else(|| installed.iter().find(|m| m.is_installed && m.is_valid));
        if let Some(model) = preferred {
            if let Err(err) = state.stt_manager.load_model(&model.id).await {
                tracing::warn!(
                    "Auto-loading installed STT model '{}' failed: {}",
                    model.id,
                    err
                );
            }
        }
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

// ============================================================================
// Assistant Core, Productivity & Windows Capability Commands
// ============================================================================

fn check_permission(state: &AppState, subject: &str, cap: Capability) -> Result<(), IpcError> {
    state
        .permissions
        .check(subject, cap)
        .map_err(|err| IpcError {
            code: "PERMISSION_DENIED".to_string(),
            message: err.to_string(),
            details: None,
        })
}

fn ipc_err<T>(code: &str, message: impl Into<String>) -> IpcResponse<T> {
    IpcResponse {
        success: false,
        data: None,
        error: Some(IpcError {
            code: code.to_string(),
            message: message.into(),
            details: None,
        }),
    }
}

fn ipc_ok<T>(data: T) -> IpcResponse<T> {
    IpcResponse {
        success: true,
        data: Some(data),
        error: None,
    }
}

#[tauri::command]
pub async fn cancel_ai_generation(state: State<'_, AppState>) -> Result<IpcResponse<bool>, String> {
    let cancelled = if let Some(tx) = state.ai_cancel_tx.lock().await.take() {
        let _ = tx.send(true);
        true
    } else {
        false
    };
    Ok(ipc_ok(cancelled))
}

#[tauri::command]
pub async fn assistant_set_voice_auto_reply(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<IpcResponse<ConversationStatus>, String> {
    if let Err(err) = check_permission(&state, "nexora.desktop", Capability::VoiceAudioIo) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    state.conversation_manager.set_auto_voice_reply(enabled);
    let status = state.conversation_manager.status().await;
    Ok(ipc_ok(status))
}

#[tauri::command]
pub async fn assistant_set_active_conversation(
    state: State<'_, AppState>,
    conversation_id: Option<String>,
) -> Result<IpcResponse<ConversationStatus>, String> {
    state
        .conversation_manager
        .set_active_conversation_id(conversation_id)
        .await;
    let status = state.conversation_manager.status().await;
    Ok(ipc_ok(status))
}

#[tauri::command]
pub async fn assistant_list_tasks(
    state: State<'_, AppState>,
    status: Option<String>,
) -> Result<IpcResponse<Vec<AssistantTask>>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::StorageRead) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    match state.storage.list_tasks(status.as_deref()) {
        Ok(list) => Ok(ipc_ok(list)),
        Err(e) => Ok(ipc_err("STORAGE_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_create_task(
    state: State<'_, AppState>,
    title: String,
    notes: Option<String>,
    priority: Option<String>,
    due_at: Option<String>,
) -> Result<IpcResponse<AssistantTask>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::StorageWrite) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    if let Err(e) = InputValidator::validate_prompt(&title) {
        return Ok(ipc_err("VALIDATION_ERROR", e.to_string()));
    }
    match state.storage.create_task(
        &title,
        notes.as_deref().unwrap_or(""),
        priority.as_deref().unwrap_or("normal"),
        due_at.as_deref(),
        "ui",
    ) {
        Ok(task) => {
            let _ =
                state
                    .audit
                    .record("DESKTOP_UI", "TASK_CREATED", &task.task_id, "SUCCESS", "{}");
            let _ = state.storage.record_assistant_action(
                "create_task",
                &format!("Created task '{}'", task.title),
                "completed",
                "{}",
                false,
            );
            Ok(ipc_ok(task))
        }
        Err(e) => Ok(ipc_err("STORAGE_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_update_task_status(
    state: State<'_, AppState>,
    task_id: String,
    status: String,
) -> Result<IpcResponse<AssistantTask>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::StorageWrite) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    match state.storage.update_task_status(&task_id, &status) {
        Ok(task) => {
            let _ = state.storage.record_assistant_action(
                "update_task",
                &format!("Marked task '{}' as {}", task.title, task.status),
                "completed",
                "{}",
                false,
            );
            Ok(ipc_ok(task))
        }
        Err(e) => Ok(ipc_err("STORAGE_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_delete_task(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<IpcResponse<()>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::StorageWrite) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    match state.storage.delete_task(&task_id) {
        Ok(_) => Ok(ipc_ok(())),
        Err(e) => Ok(ipc_err("STORAGE_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_list_memories(
    state: State<'_, AppState>,
    query: Option<String>,
    limit: Option<usize>,
) -> Result<IpcResponse<Vec<MemoryEntry>>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::StorageRead) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    match state
        .storage
        .list_memories(query.as_deref(), limit.unwrap_or(50))
    {
        Ok(list) => Ok(ipc_ok(list)),
        Err(e) => Ok(ipc_err("STORAGE_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_add_memory(
    state: State<'_, AppState>,
    category: Option<String>,
    title: Option<String>,
    content: String,
    tags: Option<String>,
) -> Result<IpcResponse<MemoryEntry>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::StorageWrite) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    if let Err(e) = InputValidator::validate_prompt(&content) {
        return Ok(ipc_err("VALIDATION_ERROR", e.to_string()));
    }
    match state.storage.upsert_memory(
        category.as_deref().unwrap_or("note"),
        title.as_deref().unwrap_or(""),
        &content,
        tags.as_deref().unwrap_or(""),
    ) {
        Ok(mem) => {
            let _ = state.audit.record(
                "DESKTOP_UI",
                "MEMORY_UPSERT",
                &mem.memory_id,
                "SUCCESS",
                "{}",
            );
            let _ = state.storage.record_assistant_action(
                "remember_fact",
                &format!("Saved encrypted memory '{}'", mem.title),
                "completed",
                "{}",
                false,
            );
            Ok(ipc_ok(mem))
        }
        Err(e) => Ok(ipc_err("STORAGE_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_delete_memory(
    state: State<'_, AppState>,
    memory_id: String,
) -> Result<IpcResponse<()>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::StorageWrite) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    match state.storage.delete_memory(&memory_id) {
        Ok(_) => Ok(ipc_ok(())),
        Err(e) => Ok(ipc_err("STORAGE_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_list_approved_roots(
    state: State<'_, AppState>,
) -> Result<IpcResponse<Vec<ApprovedRoot>>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::StorageRead) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    match state.storage.list_approved_roots() {
        Ok(roots) => Ok(ipc_ok(roots)),
        Err(e) => Ok(ipc_err("STORAGE_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_add_approved_root(
    state: State<'_, AppState>,
    path: String,
    label: Option<String>,
) -> Result<IpcResponse<ApprovedRoot>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::StorageWrite) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    let clean = path.trim().trim_matches('"');
    if let Err(e) = InputValidator::sanitize_path_traversal(clean) {
        return Ok(ipc_err("SECURITY_VIOLATION", e.to_string()));
    }
    let canon = match std::fs::canonicalize(clean) {
        Ok(p) if p.is_dir() => p,
        Ok(_) => {
            return Ok(ipc_err(
                "VALIDATION_ERROR",
                "Approved folder path must reference an existing directory.",
            ))
        }
        Err(e) => {
            return Ok(ipc_err(
                "NOT_FOUND",
                format!("Directory could not be resolved: {}", e),
            ))
        }
    };
    let canon_str = canon.to_string_lossy().to_string();
    let derived_label = label
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| canon.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_else(|| "Folder".to_string());

    match state.storage.add_approved_root(&canon_str, &derived_label) {
        Ok(root) => {
            let _ = state.audit.record(
                "DESKTOP_UI",
                "APPROVED_ROOT_ADDED",
                &root.label,
                "SUCCESS",
                "{}",
            );
            Ok(ipc_ok(root))
        }
        Err(e) => Ok(ipc_err("STORAGE_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_remove_approved_root(
    state: State<'_, AppState>,
    root_id: String,
) -> Result<IpcResponse<()>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::StorageWrite) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    match state.storage.remove_approved_root(&root_id) {
        Ok(_) => Ok(ipc_ok(())),
        Err(e) => Ok(ipc_err("STORAGE_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_search_files(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<IpcResponse<Vec<FileSearchMatch>>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::StorageRead) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    if let Err(err) = check_permission(&state, "nexora.desktop", Capability::DesktopAutomation) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    let roots = state.storage.list_approved_roots().unwrap_or_default();
    let cap = limit.unwrap_or(20).clamp(1, 50);
    match tokio::task::spawn_blocking(move || search_approved_files(&query, &roots, cap)).await {
        Ok(matches) => Ok(ipc_ok(matches)),
        Err(e) => Ok(ipc_err("TASK_JOIN_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_summarize_file(
    state: State<'_, AppState>,
    path: String,
) -> Result<IpcResponse<DocumentSummaryResult>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::StorageRead) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    if let Err(err) = check_permission(&state, "nexora.core", Capability::AiInferenceLocal) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    let roots = state.storage.list_approved_roots().unwrap_or_default();
    let offline_only = state.engine.lock().await.config().offline_only_mode;
    match summarize_approved_document(&path, &roots, &state.orchestrator, offline_only).await {
        Ok(summary) => {
            let _ = state.storage.record_assistant_action(
                "summarize_file",
                &format!("Summarized '{}'", summary.file_name),
                "completed",
                "{}",
                false,
            );
            Ok(ipc_ok(summary))
        }
        Err(e) => Ok(ipc_err("DOCUMENT_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_open_approved_path(
    state: State<'_, AppState>,
    target: String,
) -> Result<IpcResponse<String>, String> {
    if let Err(err) = check_permission(&state, "nexora.desktop", Capability::DesktopAutomation) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    let roots = state.storage.list_approved_roots().unwrap_or_default();
    let (canon, _root) = match validate_path_in_approved_roots(&target, &roots) {
        Ok(ok) => ok,
        Err(e) => return Ok(ipc_err("SECURITY_VIOLATION", e.to_string())),
    };
    let canon_str = canon.to_string_lossy().to_string();
    match tokio::task::spawn_blocking(move || open_verified_local_path(&canon)).await {
        Ok(Ok(())) => {
            let _ = state.audit.record(
                "DESKTOP_UI",
                "OPEN_APPROVED_PATH",
                &canon_str,
                "SUCCESS",
                "{}",
            );
            let _ = state.storage.record_assistant_action(
                "open_approved_path",
                &format!("Opened verified path '{}'", canon_str),
                "completed",
                "{}",
                false,
            );
            Ok(ipc_ok(canon_str))
        }
        Ok(Err(e)) => Ok(ipc_err("WINDOWS_OPEN_ERROR", e.to_string())),
        Err(e) => Ok(ipc_err("TASK_JOIN_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_get_windows_overview(
    state: State<'_, AppState>,
) -> Result<IpcResponse<WindowsSystemOverview>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::SystemTelemetryRead) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    let active_count = state
        .modules
        .list_modules()
        .await
        .into_iter()
        .filter(|m| m.state == nexora_modules::ModuleState::Active)
        .count();

    match tokio::task::spawn_blocking(move || collect_windows_system_overview(active_count, true))
        .await
    {
        Ok(Ok(overview)) => Ok(ipc_ok(overview)),
        Ok(Err(e)) => Ok(ipc_err("TELEMETRY_ERROR", e.to_string())),
        Err(e) => Ok(ipc_err("TASK_JOIN_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_list_app_catalog(
    state: State<'_, AppState>,
) -> Result<IpcResponse<Vec<AppCatalogEntry>>, String> {
    if let Err(err) = check_permission(&state, "nexora.desktop", Capability::DesktopAutomation) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    Ok(ipc_ok(curated_app_catalog()))
}

#[tauri::command]
pub async fn assistant_launch_app(
    state: State<'_, AppState>,
    app_id_or_query: String,
) -> Result<IpcResponse<AppCatalogEntry>, String> {
    if let Err(err) = check_permission(&state, "nexora.desktop", Capability::DesktopAutomation) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    let entry = match resolve_curated_app(&app_id_or_query) {
        Ok(e) => e,
        Err(e) => return Ok(ipc_err("APP_ALLOWLIST_ERROR", e.to_string())),
    };
    let entry_clone = entry.clone();
    match tokio::task::spawn_blocking(move || launch_resolved_app(&entry_clone)).await {
        Ok(Ok(())) => {
            let _ = state.audit.record(
                "DESKTOP_UI",
                "LAUNCH_CURATED_APP",
                &entry.id,
                "SUCCESS",
                "{}",
            );
            let _ = state.storage.record_assistant_action(
                "launch_app",
                &format!("Launched {}", entry.display_name),
                "completed",
                "{}",
                false,
            );
            Ok(ipc_ok(entry))
        }
        Ok(Err(e)) => Ok(ipc_err("LAUNCH_ERROR", e.to_string())),
        Err(e) => Ok(ipc_err("TASK_JOIN_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_control_volume(
    state: State<'_, AppState>,
    action: String,
    value: Option<i32>,
) -> Result<IpcResponse<VolumeState>, String> {
    if let Err(err) = check_permission(&state, "nexora.desktop", Capability::DesktopAutomation) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    let op = match action.trim().to_ascii_lowercase().as_str() {
        "get" | "status" => VolumeOperation::Get,
        "set" => VolumeOperation::Set {
            percent: value.unwrap_or(50).clamp(0, 100) as u8,
        },
        "up" | "increase" => VolumeOperation::Step {
            delta: value.unwrap_or(10).clamp(1, 50) as i8,
        },
        "down" | "decrease" => VolumeOperation::Step {
            delta: -value.unwrap_or(10).clamp(1, 50) as i8,
        },
        "mute" => VolumeOperation::Mute { muted: true },
        "unmute" => VolumeOperation::Mute { muted: false },
        other => {
            return Ok(ipc_err(
                "VALIDATION_ERROR",
                format!("Unsupported volume action '{}'", other),
            ))
        }
    };
    let is_mutation = !matches!(op, VolumeOperation::Get);
    match tokio::task::spawn_blocking(move || control_master_volume(op)).await {
        Ok(Ok(vol)) => {
            if is_mutation {
                let _ = state.audit.record(
                    "DESKTOP_UI",
                    "WINDOWS_VOLUME_CONTROL",
                    &format!("{}%", vol.percent),
                    "SUCCESS",
                    "{}",
                );
                let _ = state.storage.record_assistant_action(
                    "volume_control",
                    &format!(
                        "Set master volume to {}%{}",
                        vol.percent,
                        if vol.muted { " (muted)" } else { "" }
                    ),
                    "completed",
                    "{}",
                    false,
                );
            }
            Ok(ipc_ok(vol))
        }
        Ok(Err(e)) => Ok(ipc_err("VOLUME_CONTROL_ERROR", e.to_string())),
        Err(e) => Ok(ipc_err("TASK_JOIN_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_list_pending_confirmations(
    state: State<'_, AppState>,
) -> Result<IpcResponse<Vec<PendingConfirmation>>, String> {
    Ok(ipc_ok(state.assistant.list_pending_confirmations().await))
}

#[tauri::command]
pub async fn assistant_resolve_confirmation(
    state: State<'_, AppState>,
    action_id: Option<String>,
    approve: bool,
) -> Result<IpcResponse<AssistantActionRecord>, String> {
    if let Err(err) = check_permission(&state, "nexora.desktop", Capability::DesktopAutomation) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    match state
        .assistant
        .resolve_confirmation(action_id.as_deref(), approve)
        .await
    {
        Ok(rec) => Ok(ipc_ok(rec)),
        Err(e) => Ok(ipc_err("CONFIRMATION_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_list_actions(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<IpcResponse<Vec<AssistantActionRecord>>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::StorageRead) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    match state.storage.list_assistant_actions(limit.unwrap_or(40)) {
        Ok(list) => Ok(ipc_ok(list)),
        Err(e) => Ok(ipc_err("STORAGE_ERROR", e.to_string())),
    }
}

#[tauri::command]
pub async fn assistant_search_knowledge(
    state: State<'_, AppState>,
    query: String,
) -> Result<IpcResponse<KnowledgeSearchResult>, String> {
    if let Err(err) = check_permission(&state, "nexora.core", Capability::StorageRead) {
        return Ok(IpcResponse {
            success: false,
            data: None,
            error: Some(err),
        });
    }
    let storage = state.storage.clone();
    match tokio::task::spawn_blocking(move || search_local_knowledge(&storage, &query)).await {
        Ok(res) => Ok(ipc_ok(res)),
        Err(e) => Ok(ipc_err("TASK_JOIN_ERROR", e.to_string())),
    }
}
