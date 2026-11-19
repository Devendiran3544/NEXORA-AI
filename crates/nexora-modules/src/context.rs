use nexora_core::EventBus;
use nexora_security::PermissionGuard;
use std::sync::Arc;

pub struct ModuleContext {
    pub module_id: String,
    pub event_bus: EventBus,
    pub permission_guard: Arc<PermissionGuard>,
}

impl ModuleContext {
    pub fn new(
        module_id: &str,
        event_bus: EventBus,
        permission_guard: Arc<PermissionGuard>,
    ) -> Self {
        Self {
            module_id: module_id.to_string(),
            event_bus,
            permission_guard,
        }
    }
}
