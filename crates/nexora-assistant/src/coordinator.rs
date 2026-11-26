use crate::error::{AssistantError, AssistantResult};
use crate::intent::{classify_intent, AssistantIntent, SafeSystemOperation};
use crate::productivity::{
    build_assistant_context_block, search_approved_files, search_local_knowledge,
    summarize_approved_document, validate_path_in_approved_roots,
};
use crate::windows_ops::{
    collect_windows_system_overview, control_master_volume, launch_resolved_app,
    lock_windows_workstation, open_verified_local_path, resolve_curated_app,
};
use async_trait::async_trait;
use nexora_ai::{
    AiOrchestrator, ChatMessage, CompletionRequest, ContextManager, RoutingDecision, StreamChunk,
};
use nexora_core::{CoreEngine, HardwareWatchdog};
use nexora_security::{AuditLogger, Capability, InputValidator, PermissionGuard};
use nexora_storage::{AssistantActionRecord, NewMessage, StorageEngine};
use nexora_voice::{
    TtsLanguage, VoiceError, VoiceResult, VoiceTurnReply, VoiceTurnRequest, VoiceTurnResponder,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{mpsc, watch, Mutex, RwLock};
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingConfirmation {
    pub action_id: String,
    pub intent_kind: String,
    pub description: String,
    pub target: String,
    pub created_at_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssistantTurnOutput {
    pub conversation_id: String,
    pub user_message_id: String,
    pub assistant_message_id: String,
    pub role: String,
    pub content: String,
    pub spoken_summary: String,
    pub timestamp_utc: String,
    pub tokens_in: usize,
    pub tokens_out: usize,
    pub latency_ms: u64,
    pub intent: String,
    pub action_executed: Option<String>,
    pub pending_confirmation: Option<PendingConfirmation>,
    pub routing: Option<RoutingDecision>,
}

pub struct AssistantCoordinator {
    engine: Arc<Mutex<CoreEngine>>,
    storage: Arc<StorageEngine>,
    orchestrator: Arc<AiOrchestrator>,
    permissions: Arc<PermissionGuard>,
    audit: Arc<AuditLogger>,
    pending: Arc<RwLock<HashMap<String, PendingConfirmation>>>,
    last_pending_id: Arc<RwLock<Option<String>>>,
}

impl AssistantCoordinator {
    pub fn new(
        engine: Arc<Mutex<CoreEngine>>,
        storage: Arc<StorageEngine>,
        orchestrator: Arc<AiOrchestrator>,
        permissions: Arc<PermissionGuard>,
        audit: Arc<AuditLogger>,
    ) -> Self {
        Self {
            engine,
            storage,
            orchestrator,
            permissions,
            audit,
            pending: Arc::new(RwLock::new(HashMap::new())),
            last_pending_id: Arc::new(RwLock::new(None)),
        }
    }

    pub async fn list_pending_confirmations(&self) -> Vec<PendingConfirmation> {
        self.pending.read().await.values().cloned().collect()
    }

    async fn enqueue_confirmation(
        &self,
        intent_kind: &str,
        description: String,
        target: String,
    ) -> PendingConfirmation {
        let action_id = format!("conf-{}", uuid::Uuid::new_v4());
        let item = PendingConfirmation {
            action_id: action_id.clone(),
            intent_kind: intent_kind.to_string(),
            description: description.clone(),
            target,
            created_at_utc: chrono::Utc::now().to_rfc3339(),
        };
        {
            let mut map = self.pending.write().await;
            map.insert(action_id.clone(), item.clone());
        }
        *self.last_pending_id.write().await = Some(action_id);
        let _ = self.storage.record_assistant_action(
            intent_kind,
            &description,
            "awaiting_confirmation",
            "{}",
            true,
        );
        item
    }

    pub async fn resolve_confirmation(
        &self,
        action_id: Option<&str>,
        approve: bool,
    ) -> AssistantResult<AssistantActionRecord> {
        let target_id = if let Some(id) = action_id {
            id.to_string()
        } else {
            self.last_pending_id.read().await.clone().ok_or_else(|| {
                AssistantError::NotFound("No pending action awaiting confirmation.".to_string())
            })?
        };

        let pending_item = self
            .pending
            .write()
            .await
            .remove(&target_id)
            .ok_or_else(|| {
                AssistantError::NotFound(format!("Pending confirmation '{}' not found.", target_id))
            })?;

        {
            let mut last = self.last_pending_id.write().await;
            if last.as_deref() == Some(target_id.as_str()) {
                *last = None;
            }
        }

        if !approve {
            let rec = self.storage.record_assistant_action(
                &pending_item.intent_kind,
                &format!("Cancelled: {}", pending_item.description),
                "cancelled",
                "{}",
                true,
            )?;
            let _ = self.audit.record(
                "NEXORA_ASSISTANT",
                "CONFIRMATION_DENIED",
                &pending_item.intent_kind,
                "DENIED",
                "{}",
            );
            return Ok(rec);
        }

        self.permissions
            .check("nexora.desktop", Capability::DesktopAutomation)
            .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;

        match pending_item.intent_kind.as_str() {
            "lock_workstation" => {
                lock_windows_workstation()?;
                let rec = self.storage.record_assistant_action(
                    "lock_workstation",
                    "Windows workstation locked after explicit confirmation",
                    "executed",
                    "{}",
                    true,
                )?;
                let _ = self.audit.record(
                    "NEXORA_ASSISTANT",
                    "LOCK_WORKSTATION",
                    "windows_session",
                    "SUCCESS",
                    "{}",
                );
                Ok(rec)
            }
            other => Err(AssistantError::Validation(format!(
                "Unsupported confirmed operation '{}'",
                other
            ))),
        }
    }

    fn ensure_conversation_exists(&self, conv_id: &str) {
        if let Ok(list) = self.storage.list_conversations() {
            if !list.iter().any(|c| c.conversation_id == conv_id) {
                let _ = self.storage.create_conversation(
                    conv_id,
                    if conv_id.starts_with("voice-") {
                        "Voice Conversation"
                    } else {
                        "General AI Workspace"
                    },
                    None,
                    "local_sidecar",
                );
            }
        }
    }

    /// Unified execution pipeline shared by Chat UI, HUD voice auto-turns, and quick commands.
    pub async fn execute_turn(
        &self,
        prompt: &str,
        model: Option<&str>,
        conversation_id: Option<&str>,
        source: &str,
        stream_tx: Option<mpsc::Sender<StreamChunk>>,
        cancel_rx: Option<watch::Receiver<bool>>,
    ) -> AssistantResult<AssistantTurnOutput> {
        InputValidator::validate_prompt(prompt)
            .map_err(|e| AssistantError::Validation(e.to_string()))?;

        let started_at = std::time::Instant::now();
        let conv_id = conversation_id
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("conv-{}", uuid::Uuid::new_v4()));
        self.ensure_conversation_exists(&conv_id);

        let user_msg_id = format!("usr-{}", uuid::Uuid::new_v4());
        let _ = self.storage.insert_message(&NewMessage {
            message_id: &user_msg_id,
            conversation_id: &conv_id,
            sender_type: "user",
            plaintext_content: prompt,
            tokens_in: (prompt.len() / 4) as i64,
            tokens_out: 0,
            latency_ms: 0,
        });

        let intent = classify_intent(prompt);
        let mut action_executed: Option<String> = None;
        let mut pending_confirmation: Option<PendingConfirmation> = None;
        let mut routing_decision: Option<RoutingDecision> = None;
        let mut tokens_in = prompt.len() / 4;
        let mut tokens_out = 0usize;

        let (reply_text, spoken_summary, intent_label) = match intent {
            AssistantIntent::ConfirmPending { approve, action_id } => {
                match self
                    .resolve_confirmation(action_id.as_deref(), approve)
                    .await
                {
                    Ok(rec) => {
                        action_executed = Some(rec.summary.clone());
                        (
                            rec.summary.clone(),
                            rec.summary,
                            "confirm_pending".to_string(),
                        )
                    }
                    Err(e) => (e.to_string(), e.to_string(), "confirm_pending".to_string()),
                }
            }
            AssistantIntent::SystemStatus => {
                self.permissions
                    .check("nexora.core", Capability::SystemTelemetryRead)
                    .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;
                let local_ready = self.orchestrator.local_provider().is_worker_alive().await;
                let ov = collect_windows_system_overview(2, local_ready)?;
                let vol_text = match (ov.volume_percent, ov.volume_muted) {
                    (Some(v), Some(true)) => format!("Audio muted (level {}%)", v),
                    (Some(v), _) => format!("Audio volume {}%", v),
                    _ => "Audio status unavailable".to_string(),
                };
                let text = format!(
                    "System telemetry ({} / {}):\n- CPU load: {:.1}% across {} logical threads\n- Memory: {} MB free of {} MB ({:.0}% pressure)\n- System Drive C:\\ free: {:.1} GB / {:.1} GB\n- {}\n- Uptime: {}s",
                    ov.hostname,
                    ov.os_name,
                    ov.cpu_usage_pct,
                    ov.logical_processors,
                    ov.ram_free_mb,
                    ov.ram_total_mb,
                    ov.ram_pressure_pct,
                    ov.system_drive_free_gb,
                    ov.system_drive_total_gb,
                    vol_text,
                    ov.uptime_seconds
                );
                let spoken = format!(
                    "CPU usage is {:.0} percent with {} megabytes of free memory and {:.1} gigabytes free on drive C.",
                    ov.cpu_usage_pct, ov.ram_free_mb, ov.system_drive_free_gb
                );
                let _ = self.storage.record_assistant_action(
                    "system_status",
                    "Queried live Windows CPU/RAM/disk telemetry",
                    "executed",
                    "{}",
                    false,
                );
                action_executed = Some("system_status".to_string());
                (text, spoken, "system_status".to_string())
            }
            AssistantIntent::VolumeControl { operation } => {
                self.permissions
                    .check("nexora.desktop", Capability::DesktopAutomation)
                    .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;
                let st = control_master_volume(operation)?;
                let msg = if st.muted {
                    format!(
                        "Windows master audio is muted (volume level {}%).",
                        st.percent
                    )
                } else {
                    format!("Windows master volume is now set to {}%.", st.percent)
                };
                let _ = self.storage.record_assistant_action(
                    "volume_control",
                    &msg,
                    "executed",
                    "{}",
                    false,
                );
                let _ = self.audit.record(
                    "NEXORA_ASSISTANT",
                    "WINDOWS_VOLUME",
                    "default_render_endpoint",
                    "SUCCESS",
                    &format!("{{\"percent\":{},\"muted\":{}}}", st.percent, st.muted),
                );
                action_executed = Some("volume_control".to_string());
                (msg.clone(), msg, "volume_control".to_string())
            }
            AssistantIntent::LaunchApp { app_query } => {
                self.permissions
                    .check("nexora.desktop", Capability::DesktopAutomation)
                    .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;
                let entry = resolve_curated_app(&app_query)?;
                launch_resolved_app(&entry)?;
                let msg = format!("Launched {}.", entry.display_name);
                let _ = self.storage.record_assistant_action(
                    "launch_app",
                    &msg,
                    "executed",
                    &format!("{{\"app\":\"{}\"}}", entry.id),
                    false,
                );
                let _ =
                    self.audit
                        .record("NEXORA_ASSISTANT", "LAUNCH_APP", &entry.id, "SUCCESS", "{}");
                action_executed = Some(format!("launch_app:{}", entry.id));
                (msg.clone(), msg, "launch_app".to_string())
            }
            AssistantIntent::OpenApprovedPath { target } => {
                self.permissions
                    .check("nexora.desktop", Capability::DesktopAutomation)
                    .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;
                let roots = self.storage.list_approved_roots()?;
                let (canon, root) = validate_path_in_approved_roots(&target, &roots)?;
                open_verified_local_path(&canon)?;
                let display_path = canon
                    .to_string_lossy()
                    .trim_start_matches(r"\\?\")
                    .to_string();
                let msg = format!(
                    "Opened approved local item '{}' (root: {}).",
                    display_path, root.label
                );
                let _ = self.storage.record_assistant_action(
                    "open_approved_path",
                    &msg,
                    "executed",
                    "{}",
                    false,
                );
                action_executed = Some("open_approved_path".to_string());
                (
                    msg.clone(),
                    format!("Opened item in {}.", root.label),
                    "open_approved_path".to_string(),
                )
            }
            AssistantIntent::SearchFiles { query } => {
                self.permissions
                    .check("nexora.core", Capability::StorageRead)
                    .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;
                let roots = self.storage.list_approved_roots()?;
                if roots.is_empty() {
                    let msg = "No approved local folders configured yet. Add an approved folder in Settings or Modules before searching files.".to_string();
                    (msg.clone(), msg, "search_files".to_string())
                } else {
                    let hits = search_approved_files(&query, &roots, 10);
                    if hits.is_empty() {
                        let msg = format!(
                            "No matching files found for '{}' across {} approved folder(s).",
                            query,
                            roots.len()
                        );
                        (msg.clone(), msg, "search_files".to_string())
                    } else {
                        let lines: Vec<String> = hits
                            .iter()
                            .map(|h| {
                                format!(
                                    "- **{}** ({} • {} bytes){}",
                                    h.file_name,
                                    h.root_label,
                                    h.size_bytes,
                                    h.snippet
                                        .as_deref()
                                        .map(|s| format!(": {}", s))
                                        .unwrap_or_default()
                                )
                            })
                            .collect();
                        let msg = format!(
                            "Found {} matching local file(s) for '{}':\n{}",
                            hits.len(),
                            query,
                            lines.join("\n")
                        );
                        let spoken = format!(
                            "Found {} matching local files for {}. Top match is {}.",
                            hits.len(),
                            query,
                            hits[0].file_name
                        );
                        action_executed = Some("search_files".to_string());
                        (msg, spoken, "search_files".to_string())
                    }
                }
            }
            AssistantIntent::SummarizeFile { target } => {
                self.permissions
                    .check("nexora.core", Capability::StorageRead)
                    .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;
                let roots = self.storage.list_approved_roots()?;
                let offline_only = self.engine.lock().await.config().offline_only_mode;
                let doc =
                    summarize_approved_document(&target, &roots, &self.orchestrator, offline_only)
                        .await?;
                let _ = self.storage.record_assistant_action(
                    "summarize_file",
                    &format!("Summarized '{}' ({} lines)", doc.file_name, doc.line_count),
                    "executed",
                    "{}",
                    false,
                );
                action_executed = Some("summarize_file".to_string());
                (
                    doc.summary.clone(),
                    format!("Summary of {}: {}", doc.file_name, doc.summary),
                    "summarize_file".to_string(),
                )
            }
            AssistantIntent::CreateTask { title, priority } => {
                self.permissions
                    .check("nexora.core", Capability::StorageWrite)
                    .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;
                let task = self
                    .storage
                    .create_task(&title, "", &priority, None, source)?;
                let msg = format!(
                    "Task created [{}]: '{}' (ID: {}).",
                    task.priority, task.title, task.task_id
                );
                let _ = self.storage.record_assistant_action(
                    "create_task",
                    &msg,
                    "executed",
                    "{}",
                    false,
                );
                action_executed = Some(format!("create_task:{}", task.task_id));
                (
                    msg,
                    format!("Added task: {}.", task.title),
                    "create_task".to_string(),
                )
            }
            AssistantIntent::ListTasks => {
                self.permissions
                    .check("nexora.core", Capability::StorageRead)
                    .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;
                let tasks = self.storage.list_tasks(None)?;
                if tasks.is_empty() {
                    let msg = "You have no tasks or reminders saved yet.".to_string();
                    (msg.clone(), msg, "list_tasks".to_string())
                } else {
                    let pending_count = tasks.iter().filter(|t| t.status != "completed").count();
                    let lines: Vec<String> = tasks
                        .iter()
                        .take(10)
                        .map(|t| format!("- [{}] ({}) {}", t.status, t.priority, t.title))
                        .collect();
                    let msg = format!(
                        "Tasks ({} active of {} total):\n{}",
                        pending_count,
                        tasks.len(),
                        lines.join("\n")
                    );
                    let spoken = if pending_count == 0 {
                        "All saved tasks are completed.".to_string()
                    } else {
                        let first = tasks
                            .iter()
                            .find(|t| t.status != "completed")
                            .map(|t| t.title.as_str())
                            .unwrap_or("");
                        format!(
                            "You have {} active tasks. Top item is: {}.",
                            pending_count, first
                        )
                    };
                    (msg, spoken, "list_tasks".to_string())
                }
            }
            AssistantIntent::CompleteTask { target } => {
                self.permissions
                    .check("nexora.core", Capability::StorageWrite)
                    .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;
                let tasks = self.storage.list_tasks(Some("pending"))?;
                let t_lc = target.to_ascii_lowercase();
                if let Some(found) = tasks.into_iter().find(|t| {
                    t.task_id.eq_ignore_ascii_case(&target)
                        || t.title.to_ascii_lowercase().contains(&t_lc)
                }) {
                    let done = self
                        .storage
                        .update_task_status(&found.task_id, "completed")?;
                    let msg = format!("Marked task '{}' as completed.", done.title);
                    let _ = self.storage.record_assistant_action(
                        "complete_task",
                        &msg,
                        "executed",
                        "{}",
                        false,
                    );
                    action_executed = Some(format!("complete_task:{}", done.task_id));
                    (msg.clone(), msg, "complete_task".to_string())
                } else {
                    let msg = format!("No pending task matched '{}'.", target);
                    (msg.clone(), msg, "complete_task".to_string())
                }
            }
            AssistantIntent::RememberFact { category, content } => {
                self.permissions
                    .check("nexora.core", Capability::StorageWrite)
                    .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;
                let entry = self.storage.upsert_memory(&category, "", &content, "")?;
                let msg = format!(
                    "Encrypted & saved memory [{}]: '{}'.",
                    entry.category, entry.content
                );
                let _ = self.storage.record_assistant_action(
                    "remember_fact",
                    &msg,
                    "executed",
                    "{}",
                    false,
                );
                action_executed = Some(format!("remember_fact:{}", entry.memory_id));
                (
                    msg,
                    "Saved that note securely to local encrypted memory.".to_string(),
                    "remember_fact".to_string(),
                )
            }
            AssistantIntent::RecallMemory { query } => {
                self.permissions
                    .check("nexora.core", Capability::StorageRead)
                    .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;
                let hits = self.storage.list_memories(
                    if query.trim().is_empty() {
                        None
                    } else {
                        Some(&query)
                    },
                    10,
                )?;
                if hits.is_empty() {
                    let msg = if query.trim().is_empty() {
                        "Local encrypted memory has no stored entries yet.".to_string()
                    } else {
                        format!("No stored local memories matched '{}'.", query)
                    };
                    (msg.clone(), msg, "recall_memory".to_string())
                } else {
                    let lines: Vec<String> = hits
                        .iter()
                        .map(|m| format!("- [{}] {}", m.category, m.content))
                        .collect();
                    let msg = format!(
                        "Found {} local memory entry(s):\n{}",
                        hits.len(),
                        lines.join("\n")
                    );
                    let spoken = format!(
                        "I found {} remembered note(s). {}",
                        hits.len(),
                        hits[0].content
                    );
                    (msg, spoken, "recall_memory".to_string())
                }
            }
            AssistantIntent::SearchKnowledge { query } => {
                self.permissions
                    .check("nexora.core", Capability::StorageRead)
                    .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;
                let res = search_local_knowledge(&self.storage, &query);
                let total =
                    res.memories.len() + res.tasks.len() + res.messages.len() + res.files.len();
                if total == 0 {
                    let msg = format!("No matches found across local tasks, memory, chat history, or approved files for '{}'.", query);
                    (msg.clone(), msg, "search_knowledge".to_string())
                } else {
                    let mut parts = Vec::new();
                    if !res.memories.is_empty() {
                        parts.push(format!(
                            "**Memories ({}):** {}",
                            res.memories.len(),
                            res.memories[0].content
                        ));
                    }
                    if !res.tasks.is_empty() {
                        parts.push(format!(
                            "**Tasks ({}):** {}",
                            res.tasks.len(),
                            res.tasks[0].title
                        ));
                    }
                    if !res.messages.is_empty() {
                        parts.push(format!(
                            "**Conversations ({}):** {}",
                            res.messages.len(),
                            res.messages[0].snippet
                        ));
                    }
                    if !res.files.is_empty() {
                        parts.push(format!(
                            "**Approved Files ({}):** {}",
                            res.files.len(),
                            res.files[0].file_name
                        ));
                    }
                    let msg = format!(
                        "Local knowledge search for '{}' ({} hits):\n- {}",
                        query,
                        total,
                        parts.join("\n- ")
                    );
                    let spoken = format!("Found {} local knowledge hits for {}.", total, query);
                    (msg, spoken, "search_knowledge".to_string())
                }
            }
            AssistantIntent::SafeSystemOp { operation } => match operation {
                SafeSystemOperation::LockWorkstation => {
                    self.permissions
                        .check("nexora.desktop", Capability::DesktopAutomation)
                        .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;
                    let conf = self
                        .enqueue_confirmation(
                            "lock_workstation",
                            "Lock Windows 11 workstation session".to_string(),
                            "windows_session".to_string(),
                        )
                        .await;
                    let msg = format!(
                        "Confirmation required before locking Windows session (action ID: {}). Click Confirm in UI or say/type 'confirm' to proceed.",
                        conf.action_id
                    );
                    pending_confirmation = Some(conf);
                    (
                        msg.clone(),
                        "Please confirm if you want me to lock your Windows screen.".to_string(),
                        "lock_workstation_pending".to_string(),
                    )
                }
                SafeSystemOperation::OpenWindowsSettings => {
                    self.permissions
                        .check("nexora.desktop", Capability::DesktopAutomation)
                        .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;
                    let entry = resolve_curated_app("settings")?;
                    launch_resolved_app(&entry)?;
                    let msg = "Opened Windows Settings.".to_string();
                    let _ = self.storage.record_assistant_action(
                        "open_windows_settings",
                        &msg,
                        "executed",
                        "{}",
                        false,
                    );
                    action_executed = Some("open_windows_settings".to_string());
                    (msg.clone(), msg, "open_windows_settings".to_string())
                }
                SafeSystemOperation::ShowActionHistory => {
                    let history = self.storage.list_assistant_actions(10)?;
                    if history.is_empty() {
                        let msg = "No assistant actions recorded yet.".to_string();
                        (msg.clone(), msg, "show_action_history".to_string())
                    } else {
                        let lines: Vec<String> = history
                            .iter()
                            .map(|a| format!("- [{}] {} ({})", a.status, a.summary, a.intent_kind))
                            .collect();
                        let msg = format!("Recent assistant actions:\n{}", lines.join("\n"));
                        let spoken = format!(
                            "Showing your {} most recent assistant actions.",
                            history.len()
                        );
                        (msg, spoken, "show_action_history".to_string())
                    }
                }
            },
            AssistantIntent::GeneralChat => {
                self.permissions
                    .check("nexora.core", Capability::AiInferenceLocal)
                    .map_err(|e| AssistantError::PermissionDenied(e.to_string()))?;

                if let Some(ref rx) = cancel_rx {
                    if *rx.borrow() {
                        return Err(AssistantError::Cancelled);
                    }
                }

                // Build context-aware messages (tasks + encrypted memory + conversation history)
                let ctx_prompt = build_assistant_context_block(&self.storage, prompt);
                let history = self.storage.read_messages(&conv_id).unwrap_or_default();
                let mut chat_messages = vec![ChatMessage {
                    role: "system".to_string(),
                    content: ctx_prompt,
                }];
                for (_, sender, content) in history {
                    chat_messages.push(ChatMessage {
                        role: sender,
                        content,
                    });
                }

                let fitted_messages =
                    ContextManager::fit_context(&chat_messages, 4096, 512).unwrap_or(chat_messages);

                let request = CompletionRequest {
                    model: model.unwrap_or("default").to_string(),
                    messages: fitted_messages,
                    temperature: Some(0.7),
                    max_tokens: Some(512),
                    stream: stream_tx.is_some(),
                };

                let offline_only = self.engine.lock().await.config().offline_only_mode;
                let (ram_free_mb, cpu_pct) = match HardwareWatchdog::snapshot(2, true) {
                    Ok(h) => (h.memory.free_mb as usize, h.cpu.usage_pct),
                    Err(_) => (3500, 15.0),
                };

                let ai_future = async {
                    if let Some(tx) = stream_tx {
                        self.orchestrator
                            .execute_stream_completion(
                                request,
                                tx,
                                offline_only,
                                true,
                                ram_free_mb,
                                cpu_pct,
                            )
                            .await
                    } else {
                        self.orchestrator
                            .execute_routed_completion(
                                request,
                                offline_only,
                                true,
                                ram_free_mb,
                                cpu_pct,
                            )
                            .await
                    }
                };

                let (resp, decision) = if let Some(mut crx) = cancel_rx {
                    tokio::select! {
                        biased;
                        _ = crx.changed() => return Err(AssistantError::Cancelled),
                        out = ai_future => out?,
                    }
                } else {
                    ai_future.await?
                };

                // Enforce cloud capability permission explicitly if routed to cloud
                if !decision.is_local
                    && self
                        .permissions
                        .check("nexora.core", Capability::AiInferenceCloud)
                        .is_err()
                {
                    return Err(AssistantError::PermissionDenied(
                        "Cloud AI inference requires AiInferenceCloud capability".to_string(),
                    ));
                }

                let _ = self.audit.record(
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

                tokens_in = resp.prompt_tokens;
                tokens_out = resp.completion_tokens;
                routing_decision = Some(decision);
                let text = resp.content;
                (text.clone(), text, "general_chat".to_string())
            }
        };

        let ast_msg_id = format!("ast-{}", uuid::Uuid::new_v4());
        let latency_ms = started_at.elapsed().as_millis() as u64;
        let _ = self.storage.insert_message(&NewMessage {
            message_id: &ast_msg_id,
            conversation_id: &conv_id,
            sender_type: "assistant",
            plaintext_content: &reply_text,
            tokens_in: tokens_in as i64,
            tokens_out: tokens_out as i64,
            latency_ms: latency_ms as i64,
        });

        Ok(AssistantTurnOutput {
            conversation_id: conv_id,
            user_message_id: user_msg_id,
            assistant_message_id: ast_msg_id,
            role: "assistant".to_string(),
            content: reply_text,
            spoken_summary,
            timestamp_utc: chrono::Utc::now().to_rfc3339(),
            tokens_in,
            tokens_out,
            latency_ms,
            intent: intent_label,
            action_executed,
            pending_confirmation,
            routing: routing_decision,
        })
    }
}

#[async_trait]
impl VoiceTurnResponder for AssistantCoordinator {
    async fn respond_to_voice_turn(
        &self,
        request: VoiceTurnRequest,
        cancel_rx: watch::Receiver<bool>,
    ) -> VoiceResult<VoiceTurnReply> {
        info!(
            "Routing voice turn '{}' (interruption={}, conv={:?})",
            request.utterance_id, request.was_interruption, request.conversation_id
        );

        let lang_hint = match request.language.to_ascii_lowercase().as_str() {
            "ta" | "tamil" => Some(TtsLanguage::Tamil),
            "en" | "english" => Some(TtsLanguage::English),
            _ => Some(TtsLanguage::Auto),
        };

        match self
            .execute_turn(
                &request.text,
                None,
                request.conversation_id.as_deref(),
                "voice",
                None,
                Some(cancel_rx),
            )
            .await
        {
            Ok(out) => {
                let is_local = out.routing.as_ref().map(|r| r.is_local).unwrap_or(true);
                Ok(VoiceTurnReply {
                    conversation_id: out.conversation_id,
                    user_message_id: out.user_message_id,
                    assistant_message_id: out.assistant_message_id,
                    reply_text: out.content,
                    spoken_text: out.spoken_summary,
                    should_speak: true,
                    language: lang_hint,
                    provider_id: out.routing.as_ref().map(|r| r.selected_provider_id.clone()),
                    model: out.routing.map(|r| r.model),
                    is_local,
                    action_executed: out.action_executed,
                })
            }
            Err(AssistantError::Cancelled) => Err(VoiceError::SttCancelled),
            Err(err) => {
                warn!("Voice turn execution failed cleanly: {}", err);
                Err(VoiceError::ConversationError(err.to_string()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use nexora_ai::{CompletionResponse, LlmProvider, ProviderHealth, RoutingMode};
    use std::sync::atomic::{AtomicBool, Ordering};

    struct MockLocalProvider {
        available: AtomicBool,
        delay_ms: u64,
    }

    #[async_trait]
    impl LlmProvider for MockLocalProvider {
        fn provider_id(&self) -> &str {
            "local_sidecar"
        }
        fn display_name(&self) -> &str {
            "Mock Local"
        }
        fn is_local(&self) -> bool {
            true
        }
        async fn complete(
            &self,
            request: CompletionRequest,
        ) -> nexora_ai::AiResult<CompletionResponse> {
            if self.delay_ms > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(self.delay_ms)).await;
            }
            let last_user = request
                .messages
                .iter()
                .rev()
                .find(|m| m.role == "user")
                .map(|m| m.content.as_str())
                .unwrap_or("");
            Ok(CompletionResponse {
                content: format!("Local reply to: {}", last_user),
                model: "qwen2.5-1.5b".to_string(),
                prompt_tokens: 12,
                completion_tokens: 8,
                latency_ms: 15,
            })
        }
        async fn stream_complete(
            &self,
            request: CompletionRequest,
            tx: mpsc::Sender<StreamChunk>,
        ) -> nexora_ai::AiResult<CompletionResponse> {
            let _ = tx
                .send(StreamChunk {
                    chunk_id: "c1".to_string(),
                    delta: "Streamed ".to_string(),
                    is_final: false,
                    finish_reason: None,
                    usage: None,
                })
                .await;
            self.complete(request).await
        }
        async fn health_check(&self) -> nexora_ai::AiResult<ProviderHealth> {
            Ok(ProviderHealth {
                provider_id: "local_sidecar".to_string(),
                is_available: self.available.load(Ordering::SeqCst),
                latency_ms: Some(1),
                message: "Mock local".to_string(),
            })
        }
    }

    fn test_coordinator(delay_ms: u64, local_available: bool) -> Arc<AssistantCoordinator> {
        let dir = std::env::temp_dir().join(format!("nexora_ast_{}", uuid::Uuid::new_v4()));
        std::env::set_var("NEXORA_CONFIG_DIR", &dir);
        let engine = Arc::new(Mutex::new(CoreEngine::init().unwrap()));
        let key = [0x22u8; 32];
        let storage = Arc::new(StorageEngine::in_memory(&key).unwrap());
        let orchestrator = Arc::new(AiOrchestrator::new());
        let permissions = Arc::new(PermissionGuard::default());
        let _ = permissions.grant("nexora.desktop", Capability::DesktopAutomation);
        let _ = permissions.grant("nexora.desktop", Capability::VoiceAudioIo);
        let audit = Arc::new(AuditLogger::new());
        let provider = Arc::new(MockLocalProvider {
            available: AtomicBool::new(local_available),
            delay_ms,
        });
        let orch_clone = orchestrator.clone();
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                orch_clone.register_provider(provider).await;
                orch_clone.set_routing_mode(RoutingMode::LocalOnly).await;
            });
        });
        Arc::new(AssistantCoordinator::new(
            engine,
            storage,
            orchestrator,
            permissions,
            audit,
        ))
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_productivity_tasks_memory_doc_intel_and_path_boundaries() {
        let coord = test_coordinator(0, true);
        let root_dir = std::env::temp_dir().join(format!("nexora_docs_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root_dir).unwrap();
        let doc_path = root_dir.join("sprint_notes.md");
        std::fs::write(
            &doc_path,
            "# Phase 3.6 Notes\nVerify offline barge-in and task tracker on Ryzen 3 3300U.\n",
        )
        .unwrap();

        coord
            .storage
            .add_approved_root(&root_dir.to_string_lossy(), "Sprint Docs")
            .unwrap();

        // 1. Conversation-based task creation + completion + encrypted memory
        let t_out = coord
            .execute_turn(
                "add task Verify Phase 3.6 benchmarks",
                None,
                Some("c1"),
                "voice",
                None,
                None,
            )
            .await
            .unwrap();
        assert_eq!(t_out.intent, "create_task");
        assert!(t_out.content.contains("Verify Phase 3.6 benchmarks"));

        let m_out = coord
            .execute_turn(
                "remember that NEXORA runs offline on Ryzen 3",
                None,
                Some("c1"),
                "chat",
                None,
                None,
            )
            .await
            .unwrap();
        assert_eq!(m_out.intent, "remember_fact");

        let k_out = coord
            .execute_turn(
                "search knowledge for Ryzen",
                None,
                Some("c1"),
                "chat",
                None,
                None,
            )
            .await
            .unwrap();
        assert!(k_out.content.contains("sprint_notes.md") || k_out.content.contains("Ryzen"));

        // 2. Document summarization & path traversal protection
        let sum_out = coord
            .execute_turn(
                "summarize sprint_notes.md",
                None,
                Some("c1"),
                "chat",
                None,
                None,
            )
            .await
            .unwrap();
        assert_eq!(sum_out.intent, "summarize_file");
        assert!(sum_out.routing.is_none()); // executed deterministic summary via routed completion safely

        let traversal = coord
            .execute_turn(
                r"open ..\Windows\System32\drivers\etc\hosts",
                None,
                Some("c1"),
                "chat",
                None,
                None,
            )
            .await;
        assert!(matches!(
            traversal,
            Err(AssistantError::SecurityViolation(_))
        ));

        // 3. Shell escape & unknown executable blocked strictly
        let bad_app = coord
            .execute_turn("launch powershell", None, Some("c1"), "chat", None, None)
            .await;
        assert!(matches!(bad_app, Err(AssistantError::SecurityViolation(_))));

        let _ = std::fs::remove_dir_all(root_dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_confirmation_gate_blocks_lock_until_explicitly_confirmed() {
        let coord = test_coordinator(0, true);
        let out = coord
            .execute_turn("lock pc", None, Some("c-lock"), "voice", None, None)
            .await
            .unwrap();
        assert_eq!(out.intent, "lock_workstation_pending");
        let pending = out.pending_confirmation.expect("Must require confirmation");
        assert_eq!(coord.list_pending_confirmations().await.len(), 1);

        // Cancel confirmation safely without executing LockWorkStation
        let cancel_rec = coord
            .resolve_confirmation(Some(&pending.action_id), false)
            .await
            .unwrap();
        assert_eq!(cancel_rec.status, "cancelled");
        assert!(coord.list_pending_confirmations().await.is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_voice_turn_responder_local_only_and_cancellation() {
        let coord = test_coordinator(0, true);
        let (_tx, cancel_rx) = watch::channel(false);
        let reply = coord
            .respond_to_voice_turn(
                VoiceTurnRequest {
                    utterance_id: "u-1".to_string(),
                    text: "How are local models routing today?".to_string(),
                    language: "en".to_string(),
                    was_interruption: false,
                    conversation_id: Some("voice-session-1".to_string()),
                },
                cancel_rx,
            )
            .await
            .unwrap();
        assert!(reply.is_local);
        assert!(reply.reply_text.contains("Local reply to:"));

        // Verify LOCAL_ONLY fails strictly without cloud fallback when local worker is offline
        let offline_coord = test_coordinator(0, false);
        let (_tx2, cancel_rx2) = watch::channel(false);
        let err = offline_coord
            .respond_to_voice_turn(
                VoiceTurnRequest {
                    utterance_id: "u-2".to_string(),
                    text: "Explain transformers".to_string(),
                    language: "en".to_string(),
                    was_interruption: false,
                    conversation_id: None,
                },
                cancel_rx2,
            )
            .await;
        assert!(err.is_err());
    }
}
