use crate::error::{SecurityError, SecurityResult};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::RwLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Capability {
    StorageRead,
    StorageWrite,
    AiInferenceLocal,
    AiInferenceCloud,
    SystemTelemetryRead,
    DesktopAutomation,
    VoiceAudioIo,
    NetworkEgress,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionGrant {
    pub permission_id: String,
    pub module_id: String,
    pub capability: Capability,
    pub granted_by: String,
    pub granted_at_utc: String,
}

pub struct PermissionGuard {
    grants: RwLock<HashMap<String, HashSet<Capability>>>,
}

impl PermissionGuard {
    pub fn new() -> Self {
        Self {
            grants: RwLock::new(HashMap::new()),
        }
    }

    pub fn grant(&self, module_id: &str, capability: Capability) -> SecurityResult<()> {
        let mut map = self
            .grants
            .write()
            .map_err(|_| SecurityError::CryptoError("Permission lock poisoned".to_string()))?;

        map.entry(module_id.to_string())
            .or_default()
            .insert(capability);

        Ok(())
    }

    pub fn revoke(&self, module_id: &str, capability: Capability) -> SecurityResult<()> {
        let mut map = self
            .grants
            .write()
            .map_err(|_| SecurityError::CryptoError("Permission lock poisoned".to_string()))?;

        if let Some(set) = map.get_mut(module_id) {
            set.remove(&capability);
        }

        Ok(())
    }

    pub fn check(&self, module_id: &str, capability: Capability) -> SecurityResult<()> {
        let map = self
            .grants
            .read()
            .map_err(|_| SecurityError::CryptoError("Permission lock poisoned".to_string()))?;

        if let Some(caps) = map.get(module_id) {
            if caps.contains(&capability) {
                return Ok(());
            }
        }

        Err(SecurityError::MissingCapability(format!(
            "Module '{}' lacks capability '{:?}'",
            module_id, capability
        )))
    }

    pub fn list_capabilities(&self, module_id: &str) -> Vec<Capability> {
        let map = match self.grants.read() {
            Ok(m) => m,
            Err(_) => return Vec::new(),
        };

        map.get(module_id)
            .map(|set| set.iter().copied().collect())
            .unwrap_or_default()
    }
}

impl Default for PermissionGuard {
    fn default() -> Self {
        let guard = Self::new();
        // Core system default grants
        let _ = guard.grant("nexora.core", Capability::StorageRead);
        let _ = guard.grant("nexora.core", Capability::StorageWrite);
        let _ = guard.grant("nexora.core", Capability::SystemTelemetryRead);
        let _ = guard.grant("nexora.core", Capability::AiInferenceLocal);
        let _ = guard.grant("nexora.core", Capability::AiInferenceCloud);
        guard
    }
}
