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

#[test]
fn test_conversation_lifecycle_listing_renaming_deletion() {
    let key = [0x55u8; 32];
    let engine = StorageEngine::in_memory(&key).expect("In-memory SQLite initialization");

    engine
        .create_conversation("c-01", "Initial Title", None, "llama-3.2")
        .unwrap();
    engine
        .create_conversation("c-02", "Second Conversation", Some("openai"), "gpt-4o")
        .unwrap();

    let list = engine.list_conversations().unwrap();
    assert_eq!(list.len(), 2);

    engine.rename_conversation("c-01", "Updated Title").unwrap();
    let updated_list = engine.list_conversations().unwrap();
    let c1 = updated_list
        .iter()
        .find(|c| c.conversation_id == "c-01")
        .unwrap();
    assert_eq!(c1.title, "Updated Title");

    engine.delete_conversation("c-02").unwrap();
    let final_list = engine.list_conversations().unwrap();
    assert_eq!(final_list.len(), 1);
    assert_eq!(final_list[0].conversation_id, "c-01");
}

#[test]
fn test_migration_v2_tasks_encrypted_memory_roots_actions_and_search() {
    let key = [0x99u8; 32];
    let engine = StorageEngine::in_memory(&key).expect("In-memory SQLite initialization");

    // 1. Tasks CRUD & status transitions
    let task = engine
        .create_task(
            "Review architecture report",
            "Check privacy table",
            "high",
            None,
            "voice",
        )
        .unwrap();
    assert_eq!(task.status, "pending");
    assert_eq!(task.priority, "high");
    assert_eq!(task.source, "voice");

    let tasks = engine.list_tasks(None).unwrap();
    assert_eq!(tasks.len(), 1);
    let done = engine
        .update_task_status(&task.task_id, "completed")
        .unwrap();
    assert_eq!(done.status, "completed");
    assert!(done.completed_at.is_some());

    // 2. AES-256-GCM encrypted personal memories & search
    let mem = engine
        .upsert_memory(
            "preference",
            "Response format",
            "User prefers concise bulleted summaries on Ryzen 3 hardware",
            "ux,hardware",
        )
        .unwrap();
    assert_eq!(mem.category, "preference");
    let hits = engine.list_memories(Some("ryzen bulleted"), 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].memory_id, mem.memory_id);
    engine.delete_memory(&mem.memory_id).unwrap();
    assert!(engine.list_memories(None, 10).unwrap().is_empty());

    // 3. Approved roots & action history & decrypted message search
    let root = engine.add_approved_root(r"E:\Docs", "My Docs").unwrap();
    assert_eq!(engine.list_approved_roots().unwrap().len(), 1);
    engine.remove_approved_root(&root.root_id).unwrap();
    assert!(engine.list_approved_roots().unwrap().is_empty());

    let act = engine
        .record_assistant_action(
            "create_task",
            "Created task 'Review architecture report'",
            "executed",
            "{}",
            false,
        )
        .unwrap();
    assert_eq!(act.status, "executed");
    assert_eq!(engine.list_assistant_actions(10).unwrap().len(), 1);

    engine
        .create_conversation("c-search", "Notes", None, "qwen")
        .unwrap();
    engine
        .insert_message(&NewMessage {
            message_id: "m-s1",
            conversation_id: "c-search",
            sender_type: "user",
            plaintext_content: "Backup the offline Whisper cache folder tonight",
            tokens_in: 8,
            tokens_out: 0,
            latency_ms: 0,
        })
        .unwrap();
    let msg_hits = engine.search_messages("whisper cache", 10).unwrap();
    assert_eq!(msg_hits.len(), 1);
    assert!(msg_hits[0].snippet.contains("Whisper"));
}
