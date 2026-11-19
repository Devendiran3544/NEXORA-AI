// Security automated test: Verify zero plaintext keys in configuration and defaults
use nexora_core::AppConfig;
use nexora_security::InputValidator;

#[test]
fn test_default_config_has_no_credentials() {
    let cfg = AppConfig::default();
    let serialized = serde_json::to_string(&cfg).unwrap();

    assert!(!serialized.contains("sk-"));
    assert!(!serialized.contains("Bearer"));
    assert!(!serialized.contains("secret"));
    assert!(!serialized.contains("password"));
}

#[test]
fn test_injection_prevention_on_shell_characters() {
    let attack_strings = [
        "calc.exe",
        "; rm -rf /",
        "& dir C:\\",
        "| powershell -c Invoke-WebRequest",
        "`whoami`",
        "$(whoami)",
    ];

    for s in attack_strings {
        // Identifier validator strictly rejects shell metacharacters
        assert!(InputValidator::validate_identifier(s).is_err());
    }
}
