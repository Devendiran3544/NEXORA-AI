use crate::error::{CoreError, CoreResult};
use directories_next::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UiMode {
    FluentDesktop,
    FuturisticHud,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppConfig {
    pub version: String,
    pub ui_mode: UiMode,
    pub theme: ThemeMode,
    pub telemetry_enabled: bool,
    pub offline_only_mode: bool,
    pub active_provider_id: String,
    pub max_cpu_inference_threads: usize,
    pub memory_ceiling_mb: usize,
    pub auto_unload_ai_minutes: usize,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: "0.1.0".to_string(),
            ui_mode: UiMode::FluentDesktop,
            theme: ThemeMode::Dark,
            telemetry_enabled: true,
            offline_only_mode: false,
            active_provider_id: "local_sidecar".to_string(),
            max_cpu_inference_threads: 3, // Safe default for 4-core APU
            memory_ceiling_mb: 2048, // 2.0 GB admission budget (calibrated for 12 GB RAM / 9.91 GB usable)
            auto_unload_ai_minutes: 5,
        }
    }
}

impl AppConfig {
    pub fn validate(&self) -> CoreResult<()> {
        if self.max_cpu_inference_threads == 0 || self.max_cpu_inference_threads > 64 {
            return Err(CoreError::ConfigValidation(
                "Inference threads must be between 1 and 64".to_string(),
            ));
        }
        if self.memory_ceiling_mb < 256 || self.memory_ceiling_mb > 32768 {
            return Err(CoreError::ConfigValidation(
                "Memory ceiling must be between 256 MB and 32768 MB".to_string(),
            ));
        }
        if self.auto_unload_ai_minutes < 1 || self.auto_unload_ai_minutes > 1440 {
            return Err(CoreError::ConfigValidation(
                "Auto unload timeout must be between 1 and 1440 minutes".to_string(),
            ));
        }
        Ok(())
    }
}

pub struct ConfigManager {
    config_path: PathBuf,
}

impl ConfigManager {
    pub fn new() -> Self {
        let base_dir = if let Ok(dir) = std::env::var("NEXORA_CONFIG_DIR") {
            PathBuf::from(dir)
        } else if let Some(dirs) = ProjectDirs::from("com", "nexora", "NEXORA AI") {
            let p = dirs.config_dir().to_path_buf();
            if fs::create_dir_all(&p).is_ok() {
                p
            } else {
                PathBuf::from(".nexora/config")
            }
        } else {
            PathBuf::from(".nexora/config")
        };

        let config_path = base_dir.join("config.json");
        Self { config_path }
    }

    pub fn with_path(path: PathBuf) -> Self {
        Self { config_path: path }
    }

    pub fn config_path(&self) -> &Path {
        &self.config_path
    }

    pub fn load_or_init(&self) -> CoreResult<AppConfig> {
        if !self.config_path.exists() {
            info!(
                "Config file not found, creating defaults at {:?}",
                self.config_path
            );
            let default_cfg = AppConfig::default();
            self.save(&default_cfg)?;
            return Ok(default_cfg);
        }

        let content = fs::read_to_string(&self.config_path)?;
        match serde_json::from_str::<AppConfig>(&content) {
            Ok(cfg) => {
                cfg.validate()?;
                Ok(cfg)
            }
            Err(err) => {
                warn!(
                    "Corrupted config file at {:?}: {}. Falling back to default",
                    self.config_path, err
                );
                let default_cfg = AppConfig::default();
                self.save(&default_cfg)?;
                Ok(default_cfg)
            }
        }
    }

    pub fn save(&self, config: &AppConfig) -> CoreResult<()> {
        config.validate()?;

        if let Some(parent) = self.config_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let serialized = serde_json::to_string_pretty(config)?;
        let temp_path = self.config_path.with_extension("tmp");

        // Atomic write via temp file rename
        {
            let mut file = File::create(&temp_path)?;
            file.write_all(serialized.as_bytes())?;
            file.flush()?;
        }

        fs::rename(&temp_path, &self.config_path)?;
        info!("Saved configuration to {:?}", self.config_path);
        Ok(())
    }
}

impl Default for ConfigManager {
    fn default() -> Self {
        Self::new()
    }
}
