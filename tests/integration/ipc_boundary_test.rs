use nexora_core::HardwareWatchdog;
use nexora_security::{AuditLogger, Capability, InputValidator, PermissionGuard};
use nexora_storage::StorageEngine;

#[test]
fn test_ipc_pipeline_defense_in_depth() {
    let audit = AuditLogger::new();
    let guard = PermissionGuard::default();
    let key = [0x99u8; 32];
    let storage = StorageEngine::in_memory(&key).unwrap();

    // 1. Boundary Input Validation
    let prompt = "Analyze system memory pressure";
    assert!(InputValidator::validate_prompt(prompt).is_ok());

    // 2. Permission Guard
    assert!(guard
        .check("nexora.core", Capability::SystemTelemetryRead)
        .is_ok());

    // 3. Execution & Telemetry
    let telemetry = HardwareWatchdog::snapshot(2, true).unwrap();
    assert!(telemetry.memory.total_mb > 0);

    // 4. Persistence into Encrypted Vault
    storage
        .create_conversation(
            "c-01",
            "Memory Diagnostics",
            Some("local_sidecar"),
            "SmolLM2",
        )
        .unwrap();
    storage
        .insert_message("m-01", "c-01", "user", prompt, 4, 0, 0)
        .unwrap();
    storage
        .insert_message(
            "m-02",
            "c-01",
            "assistant",
            &format!(
                "Memory pressure is nominal: {}% load.",
                telemetry.memory.pressure_pct
            ),
            0,
            12,
            15,
        )
        .unwrap();

    // 5. Tamper-evident Audit Entry
    let audit_entry = audit
        .record(
            "TEST_USER",
            "TELEMETRY_QUERY",
            "system:memory",
            "SUCCESS",
            "{}",
        )
        .unwrap();
    assert!(AuditLogger::verify_chain(&[audit_entry]).is_ok());

    // 6. Verification of encrypted storage
    let msgs = storage.read_messages("c-01").unwrap();
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0].2, prompt);
}
