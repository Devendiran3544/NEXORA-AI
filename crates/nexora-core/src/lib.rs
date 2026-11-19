pub mod config;
pub mod error;
pub mod events;
pub mod telemetry;

pub use config::{AppConfig, ConfigManager, ThemeMode, UiMode};
pub use error::{CoreError, CoreResult};
pub use events::{CoreEvent, EventBus};
pub use telemetry::{CpuTelemetry, HardwareWatchdog, MemoryTelemetry, SystemHealth};

use std::sync::Arc;
use tracing::info;

pub struct CoreEngine {
    config_manager: ConfigManager,
    event_bus: EventBus,
    app_config: AppConfig,
}

impl CoreEngine {
    pub fn init() -> CoreResult<Self> {
        info!("Initializing NEXORA Core Engine...");
        let config_manager = ConfigManager::new();
        let app_config = config_manager.load_or_init()?;
        let event_bus = EventBus::default();

        Ok(Self {
            config_manager,
            event_bus,
            app_config,
        })
    }

    pub fn config(&self) -> &AppConfig {
        &self.app_config
    }

    pub fn event_bus(&self) -> &EventBus {
        &self.event_bus
    }

    pub fn update_config(&mut self, new_config: AppConfig) -> CoreResult<()> {
        new_config.validate()?;
        self.config_manager.save(&new_config)?;
        self.app_config = new_config;
        let _ = self
            .event_bus
            .publish(CoreEvent::ConfigUpdated(self.app_config.version.clone()));
        Ok(())
    }

    pub fn health_snapshot(&self) -> CoreResult<SystemHealth> {
        HardwareWatchdog::snapshot(0, true)
    }
}
