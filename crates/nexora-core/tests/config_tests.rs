use nexora_core::{AppConfig, ConfigManager, HardwareWatchdog, ThemeMode, UiMode};
use std::fs;

#[test]
fn test_default_config_validity() {
    let cfg = AppConfig::default();
    assert_eq!(cfg.version, "0.1.0");
    assert_eq!(cfg.ui_mode, UiMode::FluentDesktop);
    assert_eq!(cfg.theme, ThemeMode::Dark);
    assert_eq!(cfg.max_cpu_inference_threads, 3);
    assert!(cfg.validate().is_ok());
}

#[test]
fn test_config_validation_bounds() {
    let mut cfg = AppConfig {
        max_cpu_inference_threads: 0,
        ..Default::default()
    };
    assert!(cfg.validate().is_err());

    cfg.max_cpu_inference_threads = 3;
    cfg.memory_ceiling_mb = 100; // Too low (<256)
    assert!(cfg.validate().is_err());

    cfg.memory_ceiling_mb = 1500;
    cfg.auto_unload_ai_minutes = 0; // Invalid
    assert!(cfg.validate().is_err());

    cfg.auto_unload_ai_minutes = 5;
    assert!(cfg.validate().is_ok());
}

#[test]
fn test_config_atomic_file_persistence() {
    let temp_dir = std::env::temp_dir().join(format!("nexora_test_{}", uuid::Uuid::new_v4()));
    let _ = fs::create_dir_all(&temp_dir);
    let config_file = temp_dir.join("test_config.json");

    let mgr = ConfigManager::with_path(config_file.clone());
    let mut cfg = mgr.load_or_init().expect("Initial load creates default");
    assert_eq!(cfg.ui_mode, UiMode::FluentDesktop);

    cfg.ui_mode = UiMode::FuturisticHud;
    mgr.save(&cfg).expect("Atomic save should succeed");

    let reloaded = mgr.load_or_init().expect("Reload succeeds");
    assert_eq!(reloaded.ui_mode, UiMode::FuturisticHud);

    // Cleanup
    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_hardware_watchdog_snapshot() {
    let snapshot = HardwareWatchdog::snapshot(2, true).expect("Snapshot should succeed");
    assert!(!snapshot.status.is_empty());
    assert!(snapshot.cpu.logical_processors > 0);
    assert!(snapshot.memory.total_mb > 0);
    assert_eq!(snapshot.active_modules_count, 2);
    assert!(snapshot.local_ai_ready);
}
