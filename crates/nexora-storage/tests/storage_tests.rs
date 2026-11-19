use nexora_storage::{StorageCrypto, StorageEngine};

#[test]
fn test_aes_gcm_envelope_encryption() {
    let key = [0x42u8; 32];
    let nonce = [0x07u8; 12];
    let crypto = StorageCrypto::new(&key);

    let plaintext = b"Classified NEXORA Intelligence Record";
    let encrypted = crypto
        .encrypt(plaintext, &nonce)
        .expect("Encryption must succeed");

    assert_ne!(plaintext.as_slice(), encrypted.as_slice());

    let decrypted = crypto
        .decrypt(&encrypted, &nonce)
        .expect("Decryption must succeed");
    assert_eq!(plaintext.as_slice(), decrypted.as_slice());
}

#[test]
fn test_storage_engine_conversations_and_encrypted_messages() {
    let key = [0x11u8; 32];
    let engine = StorageEngine::in_memory(&key).expect("In-memory SQLite initialization");

    let conv_id = "test-conv-001";
    engine
        .create_conversation(
            conv_id,
            "System Diagnostics",
            Some("local_sidecar"),
            "SmolLM2",
        )
        .expect("Conversation creation succeeds");

    engine
        .insert_message(
            "msg-001",
            conv_id,
            "user",
            "What is the CPU status?",
            6,
            0,
            0,
        )
        .expect("Insert user message");

    engine
        .insert_message(
            "msg-002",
            conv_id,
            "assistant",
            "All 4 cores are operating at nominal frequencies.",
            0,
            9,
            42,
        )
        .expect("Insert assistant message");

    let messages = engine.read_messages(conv_id).expect("Read messages");
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].1, "user");
    assert_eq!(messages[0].2, "What is the CPU status?");
    assert_eq!(messages[1].1, "assistant");
    assert_eq!(
        messages[1].2,
        "All 4 cores are operating at nominal frequencies."
    );
}
