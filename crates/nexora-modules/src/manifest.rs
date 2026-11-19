use nexora_security::Capability;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleState {
    Unloaded,
    Registered,
    Active,
    Suspended,
    Quarantined,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleUiConfig {
    pub display_name: String,
    pub icon_name: String,
    pub route: String,
    pub sidebar: bool,
    pub has_settings: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub min_core_version: String,
    pub required_capabilities: Vec<Capability>,
    pub ui: ModuleUiConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleSummary {
    pub manifest: ModuleManifest,
    pub state: ModuleState,
    pub memory_usage_bytes: u64,
    pub last_active_utc: String,
    pub error_detail: Option<String>,
}
