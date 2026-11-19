use nexora_ai::{
    AiOrchestrator, AiRouter, ChatMessage, CompletionRequest, ContextManager, ModelManager,
    ResourceManager, RoutingContext, RoutingMode, TaskClassifier, TaskComplexity, TokenEstimator,
};
use std::fs::File;
use std::io::Write;

#[tokio::test]
async fn test_orchestrator_initialization_and_provider_switching() {
    let orchestrator = AiOrchestrator::new();
    assert_eq!(orchestrator.get_active_provider_id().await, "local_sidecar");

    // Switch to OpenAI
    orchestrator
        .set_active_provider("openai")
        .await
        .expect("Switch to openai");
    assert_eq!(orchestrator.get_active_provider_id().await, "openai");

    // Switch to Gemini
    orchestrator
        .set_active_provider("gemini")
        .await
        .expect("Switch to gemini");
    assert_eq!(orchestrator.get_active_provider_id().await, "gemini");

    // Switching to unregistered provider must fail
    assert!(orchestrator
        .set_active_provider("invalid_provider")
        .await
        .is_err());
}

#[tokio::test]
async fn test_cloud_provider_missing_key_detection() {
    let orchestrator = AiOrchestrator::new();
    orchestrator.set_active_provider("openai").await.unwrap();

    let request = CompletionRequest {
        model: "gpt-4o-mini".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: "Hello".to_string(),
        }],
        temperature: None,
        max_tokens: None,
        stream: false,
    };

    // When no key is stored in WinCred, completion must return MissingApiKey error
    let res = orchestrator.execute_completion(request).await;
    assert!(res.is_err());
    let err_str = res.err().unwrap().to_string();
    assert!(
        err_str.contains("Missing API key for provider 'openai'")
            || err_str.contains("No credentials stored")
    );
}

#[tokio::test]
async fn test_gemini_missing_key_detection() {
    let orchestrator = AiOrchestrator::new();
    orchestrator.set_active_provider("gemini").await.unwrap();

    let request = CompletionRequest {
        model: "gemini-1.5-flash".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: "Hello Gemini".to_string(),
        }],
        temperature: None,
        max_tokens: None,
        stream: false,
    };

    let res = orchestrator.execute_completion(request).await;
    assert!(res.is_err());
    let err_str = res.err().unwrap().to_string();
    assert!(err_str.contains("Missing API key for provider 'gemini'"));
}

#[tokio::test]
async fn test_model_manager_catalogue_and_trusted_source_policy() {
    let temp_dir =
        std::env::temp_dir().join(format!("nexora_test_models_{}", uuid::Uuid::new_v4()));
    let manager = ModelManager::new(Some(temp_dir.clone()));

    let models = manager.list_models().await;
    assert_eq!(models.len(), 3);

    // Verify candidate models in catalogue
    let ids: Vec<String> = models.iter().map(|m| m.id.clone()).collect();
    assert!(ids.contains(&"llama-3.2-1b-instruct".to_string()));
    assert!(ids.contains(&"qwen-2.5-1.5b-instruct".to_string()));
    assert!(ids.contains(&"smollm2-1.7b-instruct".to_string()));

    // Verify trusted domain policy
    assert!(ModelManager::is_verified_source(
        "https://huggingface.co/bartowski/Llama-3.2-1B-Instruct-GGUF/resolve/main/model.gguf"
    ));
    assert!(!ModelManager::is_verified_source(
        "http://malicious-domain.com/untrusted.gguf"
    ));

    let _ = std::fs::remove_dir_all(temp_dir);
}

#[tokio::test]
async fn test_model_manager_checksum_verification() {
    let temp_dir = std::env::temp_dir().join(format!("nexora_test_cksum_{}", uuid::Uuid::new_v4()));
    let _ = std::fs::create_dir_all(&temp_dir);
    let test_file = temp_dir.join("test_model.bin");

    let content = b"NEXORA_AI_TEST_GGUF_BYTES_VERIFICATION";
    let mut f = File::create(&test_file).unwrap();
    f.write_all(content).unwrap();
    f.flush().unwrap();

    // SHA256 of "NEXORA_AI_TEST_GGUF_BYTES_VERIFICATION"
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(content);
    let expected_hash = format!("{:x}", hasher.finalize());

    assert!(ModelManager::verify_checksum(&test_file, &expected_hash).unwrap());
    assert!(!ModelManager::verify_checksum(&test_file, "deadbeef1234").unwrap());

    let _ = std::fs::remove_dir_all(temp_dir);
}

#[tokio::test]
async fn test_ai_router_local_only_enforcement() {
    let request = CompletionRequest {
        model: "SmolLM2-1.7B-Instruct-Q4".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: "Classified enterprise query".to_string(),
        }],
        temperature: None,
        max_tokens: None,
        stream: false,
    };

    let ctx = RoutingContext {
        mode: RoutingMode::LocalOnly,
        offline_only_mode: false,
        is_internet_available: true,
        is_local_model_ready: true,
        local_active_model: "llama-3.2-1b-instruct".to_string(),
        available_ram_mb: 8000,
        cpu_pressure_pct: 12.0,
        preferred_cloud_provider: "openai".to_string(),
        has_cloud_credentials: true,
    };

    let decision = AiRouter::select_route(&request, &ctx).expect("Routing decision");
    assert!(decision.is_local);
    assert_eq!(decision.selected_provider_id, "local_sidecar");
    assert!(decision.privacy_enforced);

    // If local model is offline in LOCAL_ONLY, it must fail rather than leak to cloud
    let mut ctx_offline = ctx.clone();
    ctx_offline.is_local_model_ready = false;
    let res = AiRouter::select_route(&request, &ctx_offline);
    assert!(res.is_err());
    assert!(res.unwrap_err().to_string().contains("LOCAL_ONLY"));
}

#[tokio::test]
async fn test_ai_router_auto_hybrid_privacy_and_offline() {
    let request = CompletionRequest {
        model: "default".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: "Write a Rust function to parse JSON".to_string(),
        }],
        temperature: None,
        max_tokens: None,
        stream: false,
    };

    // 1. When offline_only_mode is enabled, AUTO_HYBRID MUST route to local
    let ctx_private = RoutingContext {
        mode: RoutingMode::AutoHybrid,
        offline_only_mode: true,
        is_internet_available: true,
        is_local_model_ready: true,
        local_active_model: "llama-3.2-1b-instruct".to_string(),
        available_ram_mb: 8000,
        cpu_pressure_pct: 10.0,
        preferred_cloud_provider: "openai".to_string(),
        has_cloud_credentials: true,
    };

    let dec1 = AiRouter::select_route(&request, &ctx_private).unwrap();
    assert!(dec1.is_local);
    assert_eq!(dec1.selected_provider_id, "local_sidecar");
    assert!(dec1.privacy_enforced);

    // 2. When internet is offline, AUTO_HYBRID routes to local
    let ctx_net_offline = RoutingContext {
        mode: RoutingMode::AutoHybrid,
        offline_only_mode: false,
        is_internet_available: false,
        is_local_model_ready: true,
        local_active_model: "llama-3.2-1b-instruct".to_string(),
        available_ram_mb: 8000,
        cpu_pressure_pct: 10.0,
        preferred_cloud_provider: "openai".to_string(),
        has_cloud_credentials: true,
    };

    let dec2 = AiRouter::select_route(&request, &ctx_net_offline).unwrap();
    assert!(dec2.is_local);
    assert_eq!(dec2.selected_provider_id, "local_sidecar");
}

#[tokio::test]
async fn test_task_classification_code_and_analysis() {
    let code_req = CompletionRequest {
        model: "default".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: "Here is my code:\n```rust\nfn main() {}\n```".to_string(),
        }],
        temperature: None,
        max_tokens: None,
        stream: false,
    };
    assert_eq!(
        TaskClassifier::classify(&code_req),
        TaskComplexity::CodeOrReasoning
    );

    let simple_req = CompletionRequest {
        model: "default".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: "Hello, how are you today?".to_string(),
        }],
        temperature: None,
        max_tokens: None,
        stream: false,
    };
    assert_eq!(
        TaskClassifier::classify(&simple_req),
        TaskComplexity::SimpleQuery
    );
}

#[tokio::test]
async fn test_context_manager_sliding_window_and_export() {
    let messages = vec![
        ChatMessage {
            role: "system".to_string(),
            content: "You are NEXORA AI.".to_string(),
        },
        ChatMessage {
            role: "user".to_string(),
            content: "Old message 1".to_string(),
        },
        ChatMessage {
            role: "assistant".to_string(),
            content: "Old response 1".to_string(),
        },
        ChatMessage {
            role: "user".to_string(),
            content: "Latest user prompt".to_string(),
        },
    ];

    // Fit within 50 tokens (should preserve system and latest user prompt)
    let fitted = ContextManager::fit_context(&messages, 100, 40).unwrap();
    assert_eq!(fitted[0].role, "system");
    assert_eq!(fitted.last().unwrap().content, "Latest user prompt");

    // Token estimation
    let tokens = TokenEstimator::estimate_tokens("Hello world, this is a test string.");
    assert!(tokens > 0 && tokens < 20);

    // Export formatting
    let export_data = vec![(
        "m-1".to_string(),
        "user".to_string(),
        "Hello".to_string(),
        "2026-11-19T10:00:00Z".to_string(),
    )];
    let md = ContextManager::export_conversation(
        "Test Chat",
        &export_data,
        nexora_ai::ExportFormat::Markdown,
    );
    assert!(md.contains("# Conversation Export: Test Chat"));
    assert!(md.contains("Hello"));
}

#[tokio::test]
async fn test_resource_manager_headroom_and_threads() {
    let rm = ResourceManager::new(1500, 3);
    assert_eq!(rm.get_memory_ceiling(), 1500);
    assert!(rm.get_recommended_threads() >= 1 && rm.get_recommended_threads() <= 3);

    // Model within budget and available system RAM
    assert!(rm.validate_model_loading_headroom(900, 3000).is_ok());

    // Model exceeding application ceiling
    assert!(rm.validate_model_loading_headroom(1800, 8000).is_err());

    // Model with insufficient system RAM headroom (<400 MB buffer)
    assert!(rm.validate_model_loading_headroom(900, 1000).is_err());
}
