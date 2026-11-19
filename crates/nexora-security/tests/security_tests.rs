use nexora_security::{AuditEntry, AuditLogger, Capability, InputValidator, PermissionGuard};

#[test]
fn test_input_validation_prompt_rules() {
    assert!(InputValidator::validate_prompt("Explain quantum computing").is_ok());
    assert!(InputValidator::validate_prompt("   ").is_err());

    // Null byte injection check
    let null_byte_attack = "Hello\0world";
    assert!(InputValidator::validate_prompt(null_byte_attack).is_err());

    // Length limit check
    let long_prompt = "a".repeat(InputValidator::MAX_PROMPT_LENGTH + 1);
    assert!(InputValidator::validate_prompt(&long_prompt).is_err());
}

#[test]
fn test_path_traversal_sanitization() {
    assert!(InputValidator::sanitize_path_traversal("data/files/doc.txt").is_ok());
    assert!(InputValidator::sanitize_path_traversal("../etc/passwd").is_err());
    assert!(InputValidator::sanitize_path_traversal("..\\Windows\\System32").is_err());
    assert!(InputValidator::sanitize_path_traversal("./nested").is_err());
    assert!(InputValidator::sanitize_path_traversal(r"\\attacker-server\share\file.txt").is_err());
    assert!(InputValidator::sanitize_path_traversal("data/%2e%2e/secret.key").is_err());
    assert!(InputValidator::sanitize_path_traversal("data/NUL").is_err());
    assert!(InputValidator::sanitize_path_traversal("data/CON.txt").is_err());
}

#[test]
fn test_permission_guard_matrix() {
    let guard = PermissionGuard::new();
    let module = "nexora.test.module";

    // Should fail initially
    assert!(guard.check(module, Capability::StorageRead).is_err());

    // Grant capability
    guard.grant(module, Capability::StorageRead).unwrap();
    assert!(guard.check(module, Capability::StorageRead).is_ok());

    // Should still fail ungranted capability
    assert!(guard.check(module, Capability::DesktopAutomation).is_err());

    // Revoke capability
    guard.revoke(module, Capability::StorageRead).unwrap();
    assert!(guard.check(module, Capability::StorageRead).is_err());
}

#[test]
fn test_tamper_evident_audit_log_chain() {
    let logger = AuditLogger::new();

    let e1 = logger
        .record("USER", "LOGIN", "session", "SUCCESS", "{}")
        .unwrap();
    let e2 = logger
        .record("USER", "QUERY", "ai:smollm", "SUCCESS", "{}")
        .unwrap();
    let e3 = logger
        .record("SYSTEM", "CONFIG", "memory_ceiling", "SUCCESS", "{}")
        .unwrap();

    let entries = vec![e1, e2.clone(), e3];
    assert!(AuditLogger::verify_chain(&entries).is_ok());

    // Introduce tampering into entry 2
    let mut tampered_entries = entries.clone();
    tampered_entries[1] = AuditEntry {
        details_json: "{\"tampered\": true}".to_string(),
        ..e2
    };

    assert!(AuditLogger::verify_chain(&tampered_entries).is_err());
}

#[test]
fn test_keyed_hmac_tamper_proofing() {
    let key = b"master_secure_dpapi_hmac_key_2026";
    let logger = AuditLogger::with_hmac_key(key);

    let e1 = logger
        .record("USER", "AUTH", "wincred", "SUCCESS", "{}")
        .unwrap();
    let e2 = logger
        .record(
            "USER",
            "SETTING_UPDATE",
            "threads",
            "SUCCESS",
            "{\"threads\":3}",
        )
        .unwrap();

    let entries = vec![e1, e2];
    // Correct key verifies successfully
    assert!(AuditLogger::verify_chain_keyed(&entries, Some(key)).is_ok());

    // Adversary without key or with wrong key fails verification
    let wrong_key = b"attacker_guessed_key_00000000000";
    assert!(AuditLogger::verify_chain_keyed(&entries, Some(wrong_key)).is_err());
}
