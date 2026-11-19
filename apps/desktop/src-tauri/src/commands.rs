use nexora_ai::{AiOrchestrator, ChatMessage, CompletionRequest};
use nexora_core::{AppConfig, CoreEngine, HardwareWatchdog, SystemHealth};
use nexora_modules::{ModuleRegistry, ModuleSummary};
use nexora_security::{AuditLogger, Capability, CredentialVault, InputValidator, PermissionGuard};
use nexora_storage::{NewMessage, StorageEngine};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::State;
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
}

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
    let mut engine = state.engine.lock().await;
    match engine.update_config(config) {
        Ok(_) => Ok(IpcResponse {
            success: true,
            data: Some(()),
            error: None,
        }),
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

    // Validate provider_id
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

#[tauri::command]
pub async fn send_ai_prompt(
    state: State<'_, AppState>,
    prompt: String,
    model: Option<String>,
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

    // Strict input validation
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

    let request = CompletionRequest {
        model: model.unwrap_or_else(|| "SmolLM2-1.7B-Instruct-Q4".to_string()),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: prompt.clone(),
        }],
        temperature: Some(0.7),
        max_tokens: Some(512),
        stream: false,
    };

    let _start_time = std::time::Instant::now();
    match state.orchestrator.execute_completion(request).await {
        Ok(resp) => {
            let msg_id = format!("msg-{}", uuid::Uuid::new_v4());
            let conv_id = "default-conv".to_string();

            // Store message in encrypted local database
            let _ = state.storage.insert_message(&NewMessage {
                message_id: &msg_id,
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
                &format!("model:{}", resp.model),
                "SUCCESS",
                &format!(
                    "{{\"latency_ms\":{},\"tokens\":{}}}",
                    resp.latency_ms, resp.completion_tokens
                ),
            );

            let val = serde_json::json!({
                "id": msg_id,
                "conversationId": conv_id,
                "role": "assistant",
                "content": resp.content,
                "timestampUtc": chrono::Utc::now().to_rfc3339(),
                "tokensIn": resp.prompt_tokens,
                "tokensOut": resp.completion_tokens,
                "latencyMs": resp.latency_ms,
            });

            Ok(IpcResponse {
                success: true,
                data: Some(val),
                error: None,
            })
        }
        Err(err) => {
            let _ = state.audit.record(
                "NEXORA_CORE",
                "AI_INFERENCE",
                "provider",
                "FAILURE",
                &format!("{{\"error\":\"{}\"}}", err),
            );

            Ok(IpcResponse {
                success: false,
                data: None,
                error: Some(IpcError {
                    code: "INFERENCE_FAILED".to_string(),
                    message: err.to_string(),
                    details: None,
                }),
            })
        }
    }
}
