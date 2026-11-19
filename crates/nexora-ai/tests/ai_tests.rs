use nexora_ai::{AiOrchestrator, ChatMessage, CompletionRequest};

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
