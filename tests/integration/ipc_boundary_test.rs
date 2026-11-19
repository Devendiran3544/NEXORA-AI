use nexora_core::HardwareWatchdog;
use nexora_security::{AuditLogger, Capability, InputValidator, PermissionGuard};
use nexora_storage::{NewMessage, StorageEngine};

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
        .create_conversation("c-01", "Memory Diagnostics", None, "SmolLM2")
        .unwrap();
    storage
        .insert_message(&NewMessage {
            message_id: "m-01",
            conversation_id: "c-01",
            sender_type: "user",
            plaintext_content: prompt,
            tokens_in: 4,
            tokens_out: 0,
            latency_ms: 0,
        })
        .unwrap();
    let assistant_content = format!(
        "Memory pressure is nominal: {}% load.",
        telemetry.memory.pressure_pct
    );
    storage
        .insert_message(&NewMessage {
            message_id: "m-02",
            conversation_id: "c-01",
            sender_type: "assistant",
            plaintext_content: &assistant_content,
            tokens_in: 0,
            tokens_out: 12,
            latency_ms: 15,
        })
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
