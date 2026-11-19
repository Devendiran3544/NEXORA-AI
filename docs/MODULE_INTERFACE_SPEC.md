# NEXORA AI — Module Interface Specification & Plugin Lifecycle Contract

**Document ID:** SPEC-MOD-006  
**Revision:** 1.0.0 (Foundation Phase)  
**Status:** APPROVED FOR IMPLEMENTATION  
**Language Standards:** Rust 2021 Edition / TypeScript 5.6+  

---

## 1. Architectural Philosophy

NEXORA AI is designed around a micro-kernel architecture. Core functionality (Voice Intelligence, Digital Memory, Document Intelligence, Universal Translation, Desktop Automation) is implemented as isolated, pluggable modules governed by explicit capability boundaries and lifecycle management.

A rogue, buggy, or compromised module must never compromise core application stability or read unauthorized system data.

---

## 2. Module Identity & Manifest Schema

Every module must be uniquely identified by a reverse-domain string: `nexora.<domain>.<name>`.

### 2.1 Manifest JSON Schema
```json
{
  "$schema": "https://nexora.ai/schemas/module-manifest.v1.json",
  "id": "nexora.system.intelligence",
  "name": "System Intelligence",
  "version": "1.0.0",
  "description": "Monitors Windows system health, memory, and performance metrics.",
  "author": "NEXORA Engineering",
  "minCoreVersion": "1.0.0",
  "permissions": [
    "system:telemetry:read",
    "storage:local:read",
    "storage:local:write"
  ],
  "entrypoint": "native",
  "ui": {
    "displayName": "System Intelligence",
    "icon": "Activity",
    "route": "/modules/system-intelligence",
    "sidebar": true,
    "hasSettings": true
  }
}
```

---

## 3. Rust Backend Trait Contract (`nexora-modules`)

```rust
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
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
pub struct ModuleManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub required_capabilities: Vec<Capability>,
    pub min_core_version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModuleState {
    Unloaded,
    Loaded,
    Active,
    Suspended,
    Quarantined,
    Error,
}

#[async_trait]
pub trait NexoraModule: Send + Sync {
    /// Returns the unique module identifier.
    fn id(&self) -> &str;

    /// Returns the immutable module manifest.
    fn manifest(&self) -> &ModuleManifest;

    /// Lifecycle hook: Called during application initialization.
    /// Allocates internal resources and registers IPC message handlers.
    async fn initialize(&mut self, ctx: Arc<ModuleContext>) -> Result<(), ModuleError>;

    /// Lifecycle hook: Transitions module into active execution state.
    async fn start(&mut self) -> Result<(), ModuleError>;

    /// Lifecycle hook: Suspends or pauses module activity to reclaim RAM.
    async fn stop(&mut self) -> Result<(), ModuleError>;

    /// Lifecycle hook: Performs clean teardown and releases locks.
    async fn teardown(&mut self) -> Result<(), ModuleError>;

    /// Inter-module event handler.
    async fn handle_event(&self, event: &ModuleEvent) -> Result<(), ModuleError>;
}
```

---

## 4. Frontend TypeScript Interface Contract

In the React presentation layer, each module exports a typed descriptor adhering to the frontend registry contract:

```typescript
export interface ModuleManifestUI {
  id: string;
  name: string;
  version: string;
  description: string;
  iconName: string;
  route: string;
  showInSidebar: boolean;
  requiredPermissions: string[];
}

export interface ModuleStateTelemetry {
  id: string;
  state: 'active' | 'suspended' | 'error' | 'unloaded';
  memoryUsageBytes: number;
  lastActiveUtc: string;
  errorDetail?: string;
}

export interface NexoraFrontendModule {
  manifest: ModuleManifestUI;
  DashboardComponent: React.ComponentType;
  SettingsComponent?: React.ComponentType;
}
```

---

## 5. Fault Isolation & Error Boundary Rules

1. **Panic Protection:** Module event handlers are executed inside `tokio::spawn` with `std::panic::catch_unwind` safety guards. A module panic emits a telemetry warning, transitions the module into `ModuleState::Quarantined`, and never crashes the native application.
2. **Permission Gate:** Prior to dispatching an IPC action or storage request on behalf of a module, the `nexora-security` engine validates that the caller holds the required `Capability`. Missing capabilities reject with `SecurityError::MissingCapability`.
3. **Execution Quotas:** Long-running module tasks are bounded by a configurable timeout (default: 15,000 ms) to prevent deadlock or UI unresponsiveness.
