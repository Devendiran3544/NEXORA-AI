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
    let rm = ResourceManager::new(2048, 3);
    assert_eq!(rm.get_memory_ceiling(), 2048);
    assert!(rm.get_recommended_threads() >= 1 && rm.get_recommended_threads() <= 3);

    // Model within budget and available system RAM (900 + 1500 = 2400 <= 3000)
    assert!(rm.validate_model_loading_headroom(900, 3000).is_ok());

    // Model exceeding configured application ceiling (2200 > 2048)
    assert!(rm.validate_model_loading_headroom(2200, 8000).is_err());

    // Model with insufficient system RAM headroom (900 + 1500 = 2400 > 2000)
    assert!(rm.validate_model_loading_headroom(900, 2000).is_err());
}

#[tokio::test]
async fn test_default_resource_manager_and_dynamic_estimation() {
    let rm = ResourceManager::default();
    assert_eq!(rm.get_memory_ceiling(), 2048);

    // Qwen 2.5 1.5B file size: 1,117,320,736 bytes (1065 MB)
    // At n_ctx = 2048: 1065 + 160 + 350 = 1575 MB
    let est = ModelManager::estimate_runtime_ram_mb(1_117_320_736, 2048);
    assert_eq!(est, 1575);

    // Admission check passes under 2048 MB ceiling with 6000 MB available RAM
    assert!(rm.validate_model_loading_headroom(est, 6000).is_ok());

    // Admission check fails under 1200 MB ceiling
    let low_rm = ResourceManager::new(1200, 3);
    assert!(low_rm.validate_model_loading_headroom(est, 6000).is_err());
}

#[tokio::test]
async fn test_local_only_mode_strictly_prohibits_cloud_fallback() {
    let request = CompletionRequest {
        model: "default".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: "What is my private data?".to_string(),
        }],
        temperature: None,
        max_tokens: None,
        stream: false,
    };

    // Case 1: LOCAL_ONLY when local worker is offline -> Must fail with LocalWorkerOffline, NEVER fallback to cloud
    let ctx_offline = RoutingContext {
        mode: RoutingMode::LocalOnly,
        offline_only_mode: false,
        is_internet_available: true,
        is_local_model_ready: false,
        local_active_model: "qwen-2.5-1.5b-instruct".to_string(),
        available_ram_mb: 8000,
        cpu_pressure_pct: 10.0,
        preferred_cloud_provider: "openai".to_string(),
        has_cloud_credentials: true,
    };

    let res = AiRouter::select_route(&request, &ctx_offline);
    assert!(
        res.is_err(),
        "Must reject with error when local worker is offline in LOCAL_ONLY mode"
    );
    match res.unwrap_err() {
        nexora_ai::AiError::LocalWorkerOffline(_) => {}
        other => panic!("Expected LocalWorkerOffline error, got: {:?}", other),
    }

    // Case 2: LOCAL_ONLY when local worker is online -> Routes to local_sidecar with privacy_enforced = true
    let ctx_online = RoutingContext {
        is_local_model_ready: true,
        ..ctx_offline
    };
    let dec = AiRouter::select_route(&request, &ctx_online)
        .expect("LOCAL_ONLY should succeed when local is ready");
    assert!(dec.is_local);
    assert!(dec.privacy_enforced);
    assert_eq!(dec.selected_provider_id, "local_sidecar");
}

#[tokio::test]
async fn test_offline_only_privacy_switch_blocks_cloud() {
    let request = CompletionRequest {
        model: "default".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: "Classify this image".to_string(),
        }],
        temperature: None,
        max_tokens: None,
        stream: false,
    };

    // When offline_only_mode = true, even in CLOUD_ONLY mode, cloud calls are strictly prohibited
    let ctx_cloud_with_privacy = RoutingContext {
        mode: RoutingMode::CloudOnly,
        offline_only_mode: true,
        is_internet_available: true,
        is_local_model_ready: true,
        local_active_model: "qwen-2.5-1.5b-instruct".to_string(),
        available_ram_mb: 8000,
        cpu_pressure_pct: 10.0,
        preferred_cloud_provider: "openai".to_string(),
        has_cloud_credentials: true,
    };

    let res = AiRouter::select_route(&request, &ctx_cloud_with_privacy);
    assert!(res.is_err());
    match res.unwrap_err() {
        nexora_ai::AiError::PrivacyViolation(_) => {}
        other => panic!("Expected PrivacyViolation, got: {:?}", other),
    }
}

// ============================================================================
// Phase 2.3: Mock Provider End-to-End Routing & Cloud Non-Invocation Tests
// ============================================================================

use async_trait::async_trait;
use nexora_ai::provider::{CompletionResponse, LlmProvider, ProviderHealth, StreamChunk};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::Mutex;

struct MockInstrumentedCloud {
    id: String,
    call_count: Arc<AtomicUsize>,
    received_prompts: Arc<Mutex<Vec<String>>>,
}

impl MockInstrumentedCloud {
    fn new(id: &str) -> (Self, Arc<AtomicUsize>, Arc<Mutex<Vec<String>>>) {
        let count = Arc::new(AtomicUsize::new(0));
        let prompts = Arc::new(Mutex::new(Vec::new()));
        (
            Self {
                id: id.to_string(),
                call_count: count.clone(),
                received_prompts: prompts.clone(),
            },
            count,
            prompts,
        )
    }
}

#[async_trait]
impl LlmProvider for MockInstrumentedCloud {
    fn provider_id(&self) -> &str {
        &self.id
    }
    fn display_name(&self) -> &str {
        "Mock Instrumented Cloud"
    }
    fn is_local(&self) -> bool {
        false
    }
    async fn complete(
        &self,
        request: CompletionRequest,
    ) -> nexora_ai::AiResult<CompletionResponse> {
        self.call_count.fetch_add(1, Ordering::SeqCst);
        let mut p = self.received_prompts.lock().await;
        for m in &request.messages {
            p.push(m.content.clone());
        }
        Ok(CompletionResponse {
            content: "Mock cloud response".to_string(),
            model: request.model,
            prompt_tokens: 12,
            completion_tokens: 8,
            latency_ms: 45,
        })
    }
    async fn stream_complete(
        &self,
        request: CompletionRequest,
        _chunk_tx: tokio::sync::mpsc::Sender<StreamChunk>,
    ) -> nexora_ai::AiResult<CompletionResponse> {
        self.complete(request).await
    }
    async fn health_check(&self) -> nexora_ai::AiResult<ProviderHealth> {
        Ok(ProviderHealth {
            provider_id: self.id.clone(),
            is_available: true,
            latency_ms: Some(15),
            message: "Mock cloud operational".to_string(),
        })
    }
}

struct MockInstrumentedLocal {
    is_ready: bool,
    fail_on_complete: bool,
    call_count: Arc<AtomicUsize>,
}

impl MockInstrumentedLocal {
    fn new(is_ready: bool, fail_on_complete: bool) -> (Self, Arc<AtomicUsize>) {
        let count = Arc::new(AtomicUsize::new(0));
        (
            Self {
                is_ready,
                fail_on_complete,
                call_count: count.clone(),
            },
            count,
        )
    }
}

#[async_trait]
impl LlmProvider for MockInstrumentedLocal {
    fn provider_id(&self) -> &str {
        "local_sidecar"
    }
    fn display_name(&self) -> &str {
        "Mock Local Sidecar"
    }
    fn is_local(&self) -> bool {
        true
    }
    async fn complete(
        &self,
        request: CompletionRequest,
    ) -> nexora_ai::AiResult<CompletionResponse> {
        self.call_count.fetch_add(1, Ordering::SeqCst);
        if self.fail_on_complete {
            return Err(nexora_ai::AiError::LocalWorkerOffline(
                "Simulated local worker engine crash during execution".to_string(),
            ));
        }
        Ok(CompletionResponse {
            content: "Mock local response".to_string(),
            model: request.model,
            prompt_tokens: 10,
            completion_tokens: 6,
            latency_ms: 12,
        })
    }
    async fn stream_complete(
        &self,
        request: CompletionRequest,
        _chunk_tx: tokio::sync::mpsc::Sender<StreamChunk>,
    ) -> nexora_ai::AiResult<CompletionResponse> {
        self.complete(request).await
    }
    async fn health_check(&self) -> nexora_ai::AiResult<ProviderHealth> {
        Ok(ProviderHealth {
            provider_id: "local_sidecar".to_string(),
            is_available: self.is_ready,
            latency_ms: Some(1),
            message: "Mock local status".to_string(),
        })
    }
}

#[tokio::test]
async fn test_orchestrator_mock_cloud_never_invoked_in_local_only() {
    let orchestrator = AiOrchestrator::new();
    orchestrator.set_routing_mode(RoutingMode::LocalOnly).await;

    // Register instrumented mock cloud provider for "openai"
    let (mock_cloud, cloud_calls, cloud_prompts) = MockInstrumentedCloud::new("openai");
    orchestrator.register_provider(Arc::new(mock_cloud)).await;

    // Register successful mock local provider
    let (mock_local, local_calls) = MockInstrumentedLocal::new(true, false);
    orchestrator.register_provider(Arc::new(mock_local)).await;

    let secret_prompt = "CONFIDENTIAL LOCAL FINANCIAL DATA 987654";
    let request = CompletionRequest {
        model: "qwen-2.5-1.5b-instruct".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: secret_prompt.to_string(),
        }],
        temperature: Some(0.2),
        max_tokens: Some(100),
        stream: false,
    };

    let res = orchestrator
        .execute_routed_completion(request, false, true, 6000, 15.0)
        .await;

    assert!(
        res.is_ok(),
        "Local execution should succeed: {:?}",
        res.err()
    );
    let (resp, decision) = res.unwrap();
    assert_eq!(decision.selected_provider_id, "local_sidecar");
    assert!(decision.is_local);
    assert!(decision.privacy_enforced);
    assert_eq!(resp.content, "Mock local response");

    // CRITICAL ASSERTIONS:
    // 1. Local provider was called exactly once
    assert_eq!(local_calls.load(Ordering::SeqCst), 1);
    // 2. Cloud provider was NEVER invoked (0 calls)
    assert_eq!(cloud_calls.load(Ordering::SeqCst), 0);
    // 3. Cloud provider NEVER received the secret prompt
    let prompts = cloud_prompts.lock().await;
    assert!(prompts.is_empty());
}

#[tokio::test]
async fn test_orchestrator_mock_cloud_never_invoked_on_local_failure() {
    let orchestrator = AiOrchestrator::new();
    orchestrator.set_routing_mode(RoutingMode::LocalOnly).await;

    let (mock_cloud, cloud_calls, cloud_prompts) = MockInstrumentedCloud::new("openai");
    orchestrator.register_provider(Arc::new(mock_cloud)).await;

    // Case 1: Local is ready during routing, but fails during execution (mid-inference crash)
    let (mock_local, local_calls) = MockInstrumentedLocal::new(true, true);
    orchestrator.register_provider(Arc::new(mock_local)).await;

    let sensitive_prompt = "DO NOT LEAK: SYSTEM TOP SECRET PASSCODE";
    let request = CompletionRequest {
        model: "qwen-2.5-1.5b-instruct".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: sensitive_prompt.to_string(),
        }],
        temperature: Some(0.2),
        max_tokens: Some(100),
        stream: false,
    };

    let res = orchestrator
        .execute_routed_completion(request.clone(), false, true, 6000, 15.0)
        .await;

    // Must return error - NEVER fallback to cloud
    assert!(
        res.is_err(),
        "Must fail when local worker fails in LocalOnly"
    );
    let err = res.err().unwrap();
    assert!(
        matches!(err, nexora_ai::AiError::LocalWorkerOffline(_)),
        "Expected LocalWorkerOffline, got: {:?}",
        err
    );

    // CRITICAL ASSERTIONS:
    // 1. Local was called
    assert_eq!(local_calls.load(Ordering::SeqCst), 1);
    // 2. Cloud was NEVER contacted (0 calls)
    assert_eq!(cloud_calls.load(Ordering::SeqCst), 0);
    // 3. Sensitive prompt was NEVER sent to cloud
    let prompts = cloud_prompts.lock().await;
    assert!(prompts.is_empty());
    drop(prompts);

    // Case 2: Local worker is reported offline before routing -> rejected at routing time
    let (mock_offline, offline_calls) = MockInstrumentedLocal::new(false, false);
    orchestrator.register_provider(Arc::new(mock_offline)).await;

    let res2 = orchestrator
        .execute_routed_completion(request, false, true, 6000, 15.0)
        .await;

    assert!(res2.is_err());
    assert_eq!(offline_calls.load(Ordering::SeqCst), 0);
    assert_eq!(cloud_calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn test_orchestrator_mock_cloud_never_invoked_in_auto_hybrid_when_offline_privacy_active() {
    let orchestrator = AiOrchestrator::new();
    assert_eq!(
        orchestrator.get_routing_mode().await,
        RoutingMode::AutoHybrid
    );

    let (mock_cloud, cloud_calls, cloud_prompts) = MockInstrumentedCloud::new("openai");
    orchestrator.register_provider(Arc::new(mock_cloud)).await;

    let (mock_local, local_calls) = MockInstrumentedLocal::new(true, false);
    orchestrator.register_provider(Arc::new(mock_local)).await;

    // Prompt contains code / complex keywords that would normally prefer cloud under AutoHybrid
    let code_prompt = "```rust\nfn calculate_fibonacci(n: u64) -> u64 { ... }\n``` Analyze step-by-step and prove correctness.";
    let request = CompletionRequest {
        model: "default".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: code_prompt.to_string(),
        }],
        temperature: Some(0.2),
        max_tokens: Some(200),
        stream: false,
    };

    // offline_only_mode = true, internet is available, but privacy switch is active
    let res = orchestrator
        .execute_routed_completion(request, true, true, 6000, 10.0)
        .await;

    assert!(
        res.is_ok(),
        "Should route to local engine under offline privacy: {:?}",
        res.err()
    );
    let (resp, decision) = res.unwrap();
    assert_eq!(decision.selected_provider_id, "local_sidecar");
    assert!(decision.is_local);
    assert!(decision.privacy_enforced);
    assert_eq!(resp.content, "Mock local response");

    // Verification:
    assert_eq!(local_calls.load(Ordering::SeqCst), 1);
    assert_eq!(cloud_calls.load(Ordering::SeqCst), 0);
    let prompts = cloud_prompts.lock().await;
    assert!(prompts.is_empty());
}

#[tokio::test]
async fn test_orchestrator_cloud_only_invokes_mock_cloud_when_permitted() {
    let orchestrator = AiOrchestrator::new();
    orchestrator.set_routing_mode(RoutingMode::CloudOnly).await;
    orchestrator.set_active_provider("openai").await.unwrap();

    let (mock_cloud, cloud_calls, cloud_prompts) = MockInstrumentedCloud::new("openai");
    orchestrator.register_provider(Arc::new(mock_cloud)).await;

    let (mock_local, local_calls) = MockInstrumentedLocal::new(true, false);
    orchestrator.register_provider(Arc::new(mock_local)).await;

    let prompt = "Explain quantum physics in brief.";
    let request = CompletionRequest {
        model: "gpt-4o-mini".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: prompt.to_string(),
        }],
        temperature: Some(0.5),
        max_tokens: Some(150),
        stream: false,
    };

    let res = orchestrator
        .execute_routed_completion(request, false, true, 6000, 10.0)
        .await;

    assert!(
        res.is_ok(),
        "CLOUD_ONLY should succeed when credentials and internet exist: {:?}",
        res.err()
    );
    let (resp, decision) = res.unwrap();
    assert_eq!(decision.selected_provider_id, "openai");
    assert!(!decision.is_local);
    assert_eq!(resp.content, "Mock cloud response");

    assert_eq!(cloud_calls.load(Ordering::SeqCst), 1);
    assert_eq!(local_calls.load(Ordering::SeqCst), 0);
    let prompts = cloud_prompts.lock().await;
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0], prompt);
}

#[tokio::test]
async fn test_orchestrator_cloud_only_fails_and_does_not_invoke_mock_cloud_in_offline_mode() {
    let orchestrator = AiOrchestrator::new();
    orchestrator.set_routing_mode(RoutingMode::CloudOnly).await;
    orchestrator.set_active_provider("openai").await.unwrap();

    let (mock_cloud, cloud_calls, _) = MockInstrumentedCloud::new("openai");
    orchestrator.register_provider(Arc::new(mock_cloud)).await;

    let (mock_local, local_calls) = MockInstrumentedLocal::new(true, false);
    orchestrator.register_provider(Arc::new(mock_local)).await;

    let request = CompletionRequest {
        model: "gpt-4o-mini".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: "Hello cloud".to_string(),
        }],
        temperature: None,
        max_tokens: None,
        stream: false,
    };

    // offline_only_mode = true
    let res = orchestrator
        .execute_routed_completion(request, true, true, 6000, 10.0)
        .await;

    assert!(
        res.is_err(),
        "Must fail with PrivacyViolation when CLOUD_ONLY runs with offline_only = true"
    );
    let err = res.err().unwrap();
    assert!(
        matches!(err, nexora_ai::AiError::PrivacyViolation(_)),
        "Expected PrivacyViolation, got: {:?}",
        err
    );

    // Zero calls to both cloud and local
    assert_eq!(cloud_calls.load(Ordering::SeqCst), 0);
    assert_eq!(local_calls.load(Ordering::SeqCst), 0);
}
