// Prevents additional console window on Windows in release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

use commands::*;
use nexora_ai::{AiOrchestrator, SidecarProcessManager};
use nexora_assistant::AssistantCoordinator;
use nexora_core::{CoreEngine, EventBus};
use nexora_modules::{async_trait, ModuleManifest, ModuleRegistry, ModuleUiConfig, NexoraModule};
use nexora_security::{AuditLogger, Capability, PermissionGuard};
use nexora_storage::StorageEngine;
use nexora_voice::{ConversationManager, SttManager, SttModelManager, TtsManager, VoiceManager};
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::info;

// --- Built-in Foundation Modules ---

struct SystemIntelligenceModule {
    manifest: ModuleManifest,
}

impl SystemIntelligenceModule {
    fn new() -> Self {
        Self {
            manifest: ModuleManifest {
                id: "nexora.system.intelligence".to_string(),
                name: "System Intelligence".to_string(),
                version: "1.0.0".to_string(),
                description: "Monitors memory, CPU thread load, and Windows performance metrics."
                    .to_string(),
                author: "NEXORA Engineering".to_string(),
                min_core_version: "0.1.0".to_string(),
                required_capabilities: vec![
                    Capability::SystemTelemetryRead,
                    Capability::StorageRead,
                ],
                ui: ModuleUiConfig {
                    display_name: "System Intelligence".to_string(),
                    icon_name: "Activity".to_string(),
                    route: "/modules/system".to_string(),
                    sidebar: true,
                    has_settings: true,
                },
            },
        }
    }
}

#[async_trait]
impl NexoraModule for SystemIntelligenceModule {
    fn id(&self) -> &str {
        &self.manifest.id
    }
    fn manifest(&self) -> &ModuleManifest {
        &self.manifest
    }
    async fn initialize(
        &mut self,
        _ctx: Arc<nexora_modules::ModuleContext>,
    ) -> Result<(), nexora_modules::ModuleError> {
        info!("System Intelligence module initialized.");
        Ok(())
    }
    async fn start(&mut self) -> Result<(), nexora_modules::ModuleError> {
        info!("System Intelligence module started.");
        Ok(())
    }
    async fn stop(&mut self) -> Result<(), nexora_modules::ModuleError> {
        info!("System Intelligence module stopped.");
        Ok(())
    }
    async fn teardown(&mut self) -> Result<(), nexora_modules::ModuleError> {
        Ok(())
    }
}

struct DigitalMemoryModule {
    manifest: ModuleManifest,
}

impl DigitalMemoryModule {
    fn new() -> Self {
        Self {
            manifest: ModuleManifest {
                id: "nexora.digital.memory".to_string(),
                name: "Digital Memory".to_string(),
                version: "1.0.0".to_string(),
                description: "Locally indexed semantic memory and conversation graph.".to_string(),
                author: "NEXORA Engineering".to_string(),
                min_core_version: "0.1.0".to_string(),
                required_capabilities: vec![Capability::StorageRead, Capability::StorageWrite],
                ui: ModuleUiConfig {
                    display_name: "Digital Memory".to_string(),
                    icon_name: "Database".to_string(),
                    route: "/modules/memory".to_string(),
                    sidebar: true,
                    has_settings: false,
                },
            },
        }
    }
}

#[async_trait]
impl NexoraModule for DigitalMemoryModule {
    fn id(&self) -> &str {
        &self.manifest.id
    }
    fn manifest(&self) -> &ModuleManifest {
        &self.manifest
    }
    async fn initialize(
        &mut self,
        _ctx: Arc<nexora_modules::ModuleContext>,
    ) -> Result<(), nexora_modules::ModuleError> {
        info!("Digital Memory module initialized.");
        Ok(())
    }
    async fn start(&mut self) -> Result<(), nexora_modules::ModuleError> {
        info!("Digital Memory module started.");
        Ok(())
    }
    async fn stop(&mut self) -> Result<(), nexora_modules::ModuleError> {
        info!("Digital Memory module stopped.");
        Ok(())
    }
    async fn teardown(&mut self) -> Result<(), nexora_modules::ModuleError> {
        Ok(())
    }
}

struct WindowsAutomationModule {
    manifest: ModuleManifest,
}

impl WindowsAutomationModule {
    fn new() -> Self {
        Self {
            manifest: ModuleManifest {
                id: "nexora.windows.automation".to_string(),
                name: "Windows Automation".to_string(),
                version: "1.0.0".to_string(),
                description:
                    "Curated Windows application launcher, audio volume control, and guarded OS actions."
                        .to_string(),
                author: "NEXORA Engineering".to_string(),
                min_core_version: "0.1.0".to_string(),
                required_capabilities: vec![
                    Capability::DesktopAutomation,
                    Capability::SystemTelemetryRead,
                ],
                ui: ModuleUiConfig {
                    display_name: "Windows Automation".to_string(),
                    icon_name: "Monitor".to_string(),
                    route: "/modules/windows".to_string(),
                    sidebar: false,
                    has_settings: true,
                },
            },
        }
    }
}

#[async_trait]
impl NexoraModule for WindowsAutomationModule {
    fn id(&self) -> &str {
        &self.manifest.id
    }
    fn manifest(&self) -> &ModuleManifest {
        &self.manifest
    }
    async fn initialize(
        &mut self,
        _ctx: Arc<nexora_modules::ModuleContext>,
    ) -> Result<(), nexora_modules::ModuleError> {
        info!("Windows Automation module initialized.");
        Ok(())
    }
    async fn start(&mut self) -> Result<(), nexora_modules::ModuleError> {
        info!("Windows Automation module started.");
        Ok(())
    }
    async fn stop(&mut self) -> Result<(), nexora_modules::ModuleError> {
        info!("Windows Automation module stopped.");
        Ok(())
    }
    async fn teardown(&mut self) -> Result<(), nexora_modules::ModuleError> {
        Ok(())
    }
}

struct ProductivityTasksModule {
    manifest: ModuleManifest,
}

impl ProductivityTasksModule {
    fn new() -> Self {
        Self {
            manifest: ModuleManifest {
                id: "nexora.productivity.tasks".to_string(),
                name: "Productivity & Tasks".to_string(),
                version: "1.0.0".to_string(),
                description:
                    "Encrypted local tasks, memories, approved folder search, and offline document summarization."
                        .to_string(),
                author: "NEXORA Engineering".to_string(),
                min_core_version: "0.1.0".to_string(),
                required_capabilities: vec![Capability::StorageRead, Capability::StorageWrite],
                ui: ModuleUiConfig {
                    display_name: "Productivity".to_string(),
                    icon_name: "CheckSquare".to_string(),
                    route: "/modules/productivity".to_string(),
                    sidebar: false,
                    has_settings: true,
                },
            },
        }
    }
}

#[async_trait]
impl NexoraModule for ProductivityTasksModule {
    fn id(&self) -> &str {
        &self.manifest.id
    }
    fn manifest(&self) -> &ModuleManifest {
        &self.manifest
    }
    async fn initialize(
        &mut self,
        _ctx: Arc<nexora_modules::ModuleContext>,
    ) -> Result<(), nexora_modules::ModuleError> {
        info!("Productivity & Tasks module initialized.");
        Ok(())
    }
    async fn start(&mut self) -> Result<(), nexora_modules::ModuleError> {
        info!("Productivity & Tasks module started.");
        Ok(())
    }
    async fn stop(&mut self) -> Result<(), nexora_modules::ModuleError> {
        info!("Productivity & Tasks module stopped.");
        Ok(())
    }
    async fn teardown(&mut self) -> Result<(), nexora_modules::ModuleError> {
        Ok(())
    }
}

fn main() {
    tracing_subscriber::fmt::init();
    info!("Starting NEXORA AI Commercial Desktop Application...");

    let engine = CoreEngine::init().expect("Failed to initialize CoreEngine");

    // Master database key (in production derived via DPAPI)
    let master_key: [u8; 32] = [
        0x4e, 0x45, 0x58, 0x4f, 0x52, 0x41, 0x5f, 0x41, 0x49, 0x5f, 0x43, 0x4f, 0x52, 0x45, 0x5f,
        0x4b, 0x45, 0x59, 0x5f, 0x32, 0x30, 0x32, 0x36, 0x5f, 0x56, 0x41, 0x55, 0x4c, 0x54, 0x30,
        0x30, 0x31,
    ];

    let storage = Arc::new(
        StorageEngine::new(None, &master_key).expect("Failed to initialize StorageEngine"),
    );
    let permissions = Arc::new(PermissionGuard::default());
    let _ = permissions.grant("nexora.desktop", Capability::VoiceAudioIo);
    let _ = permissions.grant("nexora.desktop", Capability::AiInferenceLocal);
    let _ = permissions.grant("nexora.desktop", Capability::DesktopAutomation);
    let audit = Arc::new(AuditLogger::new());
    let orchestrator = Arc::new(AiOrchestrator::new());
    orchestrator
        .resource_manager()
        .set_memory_ceiling(engine.config().memory_ceiling_mb);

    let init_storage = storage.clone();
    let init_permissions = permissions.clone();
    let init_audit = audit.clone();
    let (
        engine,
        orchestrator,
        sidecar,
        voice_manager,
        stt_manager,
        tts_manager,
        conversation_manager,
        assistant,
        modules,
    ) = tauri::async_runtime::block_on(async move {
        if engine.config().offline_only_mode {
            orchestrator
                .set_routing_mode(nexora_ai::RoutingMode::LocalOnly)
                .await;
        }
        let engine = Arc::new(Mutex::new(engine));
        let sidecar = Arc::new(SidecarProcessManager::new(
            8080,
            orchestrator.local_provider(),
        ));
        let voice_manager = Arc::new(VoiceManager::default());
        let stt_model_manager = Arc::new(SttModelManager::new(None));
        let stt_manager = Arc::new(SttManager::new(
            stt_model_manager,
            orchestrator.resource_manager(),
        ));
        let _ = stt_manager.ensure_worker_started().await;
        let tts_manager = Arc::new(TtsManager::new(orchestrator.resource_manager()));
        tts_manager.ensure_worker_started().await;
        let conversation_manager = Arc::new(ConversationManager::new(
            voice_manager.clone(),
            tts_manager.clone(),
            stt_manager.clone(),
            orchestrator.resource_manager(),
        ));
        conversation_manager.ensure_started().await;

        let assistant = Arc::new(AssistantCoordinator::new(
            engine.clone(),
            init_storage,
            orchestrator.clone(),
            init_permissions.clone(),
            init_audit,
        ));
        conversation_manager
            .set_turn_responder(Some(assistant.clone()))
            .await;

        let event_bus = EventBus::default();
        let modules = Arc::new(ModuleRegistry::new(event_bus, init_permissions));

        // Register built-in foundation modules
        let _ = modules
            .register(Box::new(SystemIntelligenceModule::new()))
            .await;
        let _ = modules.register(Box::new(DigitalMemoryModule::new())).await;
        let _ = modules
            .register(Box::new(WindowsAutomationModule::new()))
            .await;
        let _ = modules
            .register(Box::new(ProductivityTasksModule::new()))
            .await;

        // Start default active modules
        let _ = modules.start_module("nexora.system.intelligence").await;
        let _ = modules.start_module("nexora.digital.memory").await;
        let _ = modules.start_module("nexora.windows.automation").await;
        let _ = modules.start_module("nexora.productivity.tasks").await;

        (
            engine,
            orchestrator,
            sidecar,
            voice_manager,
            stt_manager,
            tts_manager,
            conversation_manager,
            assistant,
            modules,
        )
    });

    let shutdown_voice = voice_manager.clone();
    let shutdown_stt = stt_manager.clone();
    let shutdown_tts = tts_manager.clone();
    let shutdown_conv = conversation_manager.clone();
    let shutdown_sidecar = sidecar.clone();

    let app_state = AppState {
        engine: engine.clone(),
        storage,
        orchestrator: orchestrator.clone(),
        modules,
        audit,
        permissions,
        sidecar: sidecar.clone(),
        voice_manager,
        stt_manager,
        tts_manager,
        conversation_manager,
        assistant,
        ai_cancel_tx: Arc::new(Mutex::new(None)),
    };

    // Non-blocking background startup of local AI sidecar + installed GGUF (Qwen 2.5 1.5B)
    let boot_engine = engine;
    let boot_orch = orchestrator;
    let boot_sidecar = sidecar;
    tauri::async_runtime::spawn(async move {
        if SidecarProcessManager::resolve_script_path().is_none() {
            return;
        }
        let has_installed = boot_orch
            .model_manager()
            .list_models()
            .await
            .into_iter()
            .any(|m| m.is_installed);
        if !has_installed {
            return;
        }
        if let Ok(h) = nexora_core::HardwareWatchdog::snapshot(2, true) {
            if h.memory.free_mb < 1500 {
                return;
            }
        }
        if boot_sidecar.start().await.is_ok() {
            let _ = ensure_active_model_loaded_in_sidecar(&boot_engine, &boot_orch, &boot_sidecar)
                .await;
        }
    });

    let app = tauri::Builder::default()
        .manage(app_state)
        .setup(|app| {
            use tauri::{Emitter, Manager};
            let handle = app.handle().clone();
            let state = app.state::<AppState>();
            let mut rx = state.voice_manager.subscribe_telemetry();
            let voice_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                while let Ok(evt) = rx.recv().await {
                    let _ = voice_handle.emit("voice-telemetry", evt);
                }
            });

            let mut stt_rx = state.stt_manager.subscribe();
            let stt_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                while let Ok(evt) = stt_rx.recv().await {
                    let _ = stt_handle.emit("stt-telemetry", evt);
                }
            });

            let mut tts_rx = state.tts_manager.subscribe();
            let tts_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                while let Ok(evt) = tts_rx.recv().await {
                    let _ = tts_handle.emit("tts-telemetry", evt);
                }
            });

            let mut conv_rx = state.conversation_manager.subscribe();
            let conv_handle = handle;
            tauri::async_runtime::spawn(async move {
                while let Ok(evt) = conv_rx.recv().await {
                    let _ = conv_handle.emit("conversation-telemetry", evt);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_system_health,
            get_app_config,
            save_app_config,
            list_modules,
            toggle_module,
            store_credential,
            check_credential_status,
            send_ai_prompt,
            list_conversations,
            create_conversation,
            delete_conversation,
            rename_conversation,
            get_conversation_messages,
            export_conversation,
            list_models,
            set_active_model,
            remove_model,
            get_storage_usage,
            get_routing_mode,
            set_routing_mode,
            check_providers_health,
            get_resource_snapshot,
            start_local_sidecar,
            stop_local_sidecar,
            voice_start_capture,
            voice_stop_capture,
            voice_get_status,
            voice_list_devices,
            voice_update_config,
            stt_list_models,
            stt_get_status,
            stt_load_model,
            stt_unload_model,
            stt_download_model,
            stt_cancel_download,
            stt_get_download_progress,
            stt_remove_model,
            stt_update_config,
            stt_transcribe_last_utterance,
            stt_cancel_transcription,
            tts_list_voices,
            tts_get_status,
            tts_speak,
            tts_stop,
            tts_pause,
            tts_resume,
            tts_clear_queue,
            tts_update_config,
            conversation_start,
            conversation_stop,
            conversation_get_status,
            conversation_interrupt,
            conversation_update_barge_in_config,
            conversation_clear_error,
            cancel_ai_generation,
            assistant_set_voice_auto_reply,
            assistant_set_active_conversation,
            assistant_list_tasks,
            assistant_create_task,
            assistant_update_task_status,
            assistant_delete_task,
            assistant_list_memories,
            assistant_add_memory,
            assistant_delete_memory,
            assistant_list_approved_roots,
            assistant_add_approved_root,
            assistant_remove_approved_root,
            assistant_search_files,
            assistant_summarize_file,
            assistant_open_approved_path,
            assistant_get_windows_overview,
            assistant_list_app_catalog,
            assistant_launch_app,
            assistant_control_volume,
            assistant_list_pending_confirmations,
            assistant_resolve_confirmation,
            assistant_list_actions,
            assistant_search_knowledge,
        ])
        .build(tauri::generate_context!())
        .expect("Error while building NEXORA AI desktop application");

    let shutdown_done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    app.run(move |app_handle, event| {
        if let tauri::RunEvent::WindowEvent {
            event: tauri::WindowEvent::CloseRequested { .. },
            ..
        } = event
        {
            app_handle.exit(0);
        }

        if matches!(
            event,
            tauri::RunEvent::Exit | tauri::RunEvent::ExitRequested { .. }
        ) && shutdown_done
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            )
            .is_ok()
        {
            let cm = shutdown_conv.clone();
            let vm = shutdown_voice.clone();
            let sm = shutdown_stt.clone();
            let tm = shutdown_tts.clone();
            let sc = shutdown_sidecar.clone();
            let _ = std::thread::spawn(move || {
                if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    rt.block_on(async move {
                        let _ =
                            tokio::time::timeout(std::time::Duration::from_secs(2), cm.shutdown())
                                .await;
                        let _ = tokio::time::timeout(
                            std::time::Duration::from_secs(2),
                            vm.stop_capture(),
                        )
                        .await;
                        let _ =
                            tokio::time::timeout(std::time::Duration::from_secs(2), sm.shutdown())
                                .await;
                        let _ =
                            tokio::time::timeout(std::time::Duration::from_secs(2), tm.shutdown())
                                .await;
                        let _ = sc.stop().await;
                    });
                }
            })
            .join();
        }
    });
}
