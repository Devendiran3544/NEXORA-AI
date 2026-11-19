use nexora_storage::{NewMessage, StorageCrypto, StorageEngine};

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
        .create_conversation(conv_id, "System Diagnostics", None, "SmolLM2")
        .expect("Conversation creation succeeds");

    engine
        .insert_message(&NewMessage {
            message_id: "msg-001",
            conversation_id: conv_id,
            sender_type: "user",
            plaintext_content: "What is the CPU status?",
            tokens_in: 6,
            tokens_out: 0,
            latency_ms: 0,
        })
        .expect("Insert user message");

    engine
        .insert_message(&NewMessage {
            message_id: "msg-002",
            conversation_id: conv_id,
            sender_type: "assistant",
            plaintext_content: "All 4 cores are operating at nominal frequencies.",
            tokens_in: 0,
            tokens_out: 9,
            latency_ms: 42,
        })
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
