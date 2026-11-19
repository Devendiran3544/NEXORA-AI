use async_trait::async_trait;
use nexora_core::EventBus;
use nexora_modules::{
    ModuleContext, ModuleError, ModuleManifest, ModuleRegistry, ModuleState, ModuleUiConfig,
    NexoraModule,
};
use nexora_security::PermissionGuard;
use std::sync::Arc;

struct MockIntelligenceModule {
    manifest: ModuleManifest,
    initialized: bool,
    started: bool,
}

impl MockIntelligenceModule {
    fn new(id: &str) -> Self {
        Self {
            manifest: ModuleManifest {
                id: id.to_string(),
                name: "Mock Intelligence".to_string(),
                version: "1.0.0".to_string(),
                description: "Test module".to_string(),
                author: "Test Author".to_string(),
                min_core_version: "0.1.0".to_string(),
                required_capabilities: vec![],
                ui: ModuleUiConfig {
                    display_name: "Mock".to_string(),
                    icon_name: "Activity".to_string(),
                    route: "/mock".to_string(),
                    sidebar: true,
                    has_settings: false,
                },
            },
            initialized: false,
            started: false,
        }
    }
}

#[async_trait]
impl NexoraModule for MockIntelligenceModule {
    fn id(&self) -> &str {
        &self.manifest.id
    }
    fn manifest(&self) -> &ModuleManifest {
        &self.manifest
    }
    async fn initialize(&mut self, _ctx: Arc<ModuleContext>) -> Result<(), ModuleError> {
        self.initialized = true;
        Ok(())
    }
    async fn start(&mut self) -> Result<(), ModuleError> {
        self.started = true;
        Ok(())
    }
    async fn stop(&mut self) -> Result<(), ModuleError> {
        self.started = false;
        Ok(())
    }
    async fn teardown(&mut self) -> Result<(), ModuleError> {
        Ok(())
    }
}

#[tokio::test]
async fn test_module_registry_lifecycle() {
    let bus = EventBus::default();
    let guard = Arc::new(PermissionGuard::default());
    let registry = ModuleRegistry::new(bus, guard);

    let module_id = "nexora.test.mock";
    registry
        .register(Box::new(MockIntelligenceModule::new(module_id)))
        .await
        .expect("Registration succeeds");

    // Duplicate registration must fail
    assert!(registry
        .register(Box::new(MockIntelligenceModule::new(module_id)))
        .await
        .is_err());

    let mods = registry.list_modules().await;
    assert_eq!(mods.len(), 1);
    assert_eq!(mods[0].state, ModuleState::Registered);

    // Start module
    registry
        .start_module(module_id)
        .await
        .expect("Start module");
    let mods = registry.list_modules().await;
    assert_eq!(mods[0].state, ModuleState::Active);

    // Stop module
    registry.stop_module(module_id).await.expect("Stop module");
    let mods = registry.list_modules().await;
    assert_eq!(mods[0].state, ModuleState::Suspended);
}
