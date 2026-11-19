use crate::context::ModuleContext;
use crate::error::{ModuleError, ModuleResult};
use crate::manifest::{ModuleManifest, ModuleState, ModuleSummary};
use crate::module_trait::NexoraModule;
use nexora_core::EventBus;
use nexora_security::PermissionGuard;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::info;

struct ModuleEntry {
    module: Box<dyn NexoraModule>,
    state: ModuleState,
    last_active: String,
    error: Option<String>,
}

pub struct ModuleRegistry {
    entries: RwLock<HashMap<String, ModuleEntry>>,
    event_bus: EventBus,
    permission_guard: Arc<PermissionGuard>,
}

impl ModuleRegistry {
    pub fn new(event_bus: EventBus, permission_guard: Arc<PermissionGuard>) -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
            event_bus,
            permission_guard,
        }
    }

    pub async fn register(&self, module: Box<dyn NexoraModule>) -> ModuleResult<()> {
        let id = module.id().to_string();
        let mut map = self.entries.write().await;

        if map.contains_key(&id) {
            return Err(ModuleError::ManifestError(format!(
                "Module '{}' is already registered",
                id
            )));
        }

        let entry = ModuleEntry {
            module,
            state: ModuleState::Registered,
            last_active: chrono::Utc::now().to_rfc3339(),
            error: None,
        };

        map.insert(id.clone(), entry);
        info!("Registered module '{}'", id);
        Ok(())
    }

    pub async fn start_module(&self, id: &str) -> ModuleResult<()> {
        let mut map = self.entries.write().await;
        let entry = map
            .get_mut(id)
            .ok_or_else(|| ModuleError::NotFound(id.to_string()))?;

        if entry.state == ModuleState::Active {
            return Ok(());
        }

        let ctx = Arc::new(ModuleContext::new(
            id,
            self.event_bus.clone(),
            self.permission_guard.clone(),
        ));

        // Initialize if registered
        if entry.state == ModuleState::Registered || entry.state == ModuleState::Unloaded {
            entry.module.initialize(ctx).await?;
        }

        entry.module.start().await?;
        entry.state = ModuleState::Active;
        entry.last_active = chrono::Utc::now().to_rfc3339();
        info!("Started module '{}'", id);
        Ok(())
    }

    pub async fn stop_module(&self, id: &str) -> ModuleResult<()> {
        let mut map = self.entries.write().await;
        let entry = map
            .get_mut(id)
            .ok_or_else(|| ModuleError::NotFound(id.to_string()))?;

        if entry.state != ModuleState::Active {
            return Ok(());
        }

        entry.module.stop().await?;
        entry.state = ModuleState::Suspended;
        info!("Stopped module '{}'", id);
        Ok(())
    }

    pub async fn list_modules(&self) -> Vec<ModuleSummary> {
        let map = self.entries.read().await;
        map.values()
            .map(|e| ModuleSummary {
                manifest: e.module.manifest().clone(),
                state: e.state,
                memory_usage_bytes: 0,
                last_active_utc: e.last_active.clone(),
                error_detail: e.error.clone(),
            })
            .collect()
    }
}
