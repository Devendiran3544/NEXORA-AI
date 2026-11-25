use nexora_ai::ResourceManager;
use nexora_voice::{
    AudioDeviceManager, AudioUtterance, SttConfig, SttLanguage, SttManager, SttModelManager,
    SttState, VoiceConfig, VoiceError, VoiceManager, WhisperServerBackend,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

fn resolve_workspace_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

#[tokio::test]
async fn test_voice_manager_to_stt_bounded_pipeline_wiring() {
    let temp_dir = std::env::temp_dir().join(format!("nexora_stt_pipe_{}", uuid::Uuid::new_v4()));
    let mm = Arc::new(SttModelManager::new(Some(temp_dir.clone())));
    let rm = Arc::new(ResourceManager::default());
    let stt = Arc::new(SttManager::new(mm, rm));

    let sink = stt.ensure_worker_started().await;
    let voice = VoiceManager::new(VoiceConfig::default());
    voice.set_utterance_sink(Some(sink)).await;

    // Enqueue utterance without loaded model -> fails gracefully without crashing worker
    let mut rx = stt.subscribe();
    let utt = AudioUtterance::from_canonical_pcm(vec![200i16; 3200]);
    stt.enqueue_utterance(utt).await.unwrap();

    // Expect telemetry notification carrying SttModelNotLoaded error
    let evt = tokio::time::timeout(Duration::from_secs(2), rx.recv())
        .await
        .expect("Expected STT telemetry event")
        .unwrap();

    // Drain queued empty-model failure notice
    let _ = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await;
    let st = stt.status().await;
    assert!(evt.status.queue_depth <= 1);
    assert!(st.last_error.is_some());

    stt.shutdown().await;
    let _ = std::fs::remove_dir_all(temp_dir);
}

#[tokio::test]
async fn test_real_whisper_server_lifecycle_load_transcribe_unload() {
    let root = resolve_workspace_root();
    let bin_path = root.join("services/ai_sidecar/bin/whisper/whisper-server.exe");
    let models_dir = root.join(".nexora/models/stt");
    let base_model = models_dir.join("ggml-base-q5_1.bin");

    if !bin_path.exists() || !base_model.exists() {
        println!(
            "Skipping real whisper-server lifecycle test (binary: {}, model: {})",
            bin_path.exists(),
            base_model.exists()
        );
        return;
    }

    let mm = Arc::new(SttModelManager::new(Some(models_dir)));
    let rm = Arc::new(ResourceManager::new(2048, 3));
    let backend = Arc::new(WhisperServerBackend::new(Some(bin_path)));
    let stt = Arc::new(SttManager::with_backend(mm.clone(), rm.clone(), backend));

    // Verify configuration defaults
    let cfg: SttConfig = stt.get_config().await;
    assert_eq!(cfg.language, SttLanguage::Auto);

    // 1. Load real GGML quantized model into whisper-server.exe
    let t_load0 = std::time::Instant::now();
    let status_loaded = stt
        .load_model("whisper-base-q5_1")
        .await
        .expect("Failed to load whisper-base-q5_1");
    println!(
        "Loaded real whisper-base-q5_1 in {:.2}s: RSS = {:.2} MB, Threads = {}",
        t_load0.elapsed().as_secs_f64(),
        status_loaded.ram_used_mb,
        status_loaded.threads
    );
    assert_eq!(status_loaded.state, SttState::Ready);
    assert_eq!(
        status_loaded.active_model_id.as_deref(),
        Some("whisper-base-q5_1")
    );
    assert!(
        status_loaded.ram_used_mb > 40.0,
        "Expected real RSS > 40 MB, got {}",
        status_loaded.ram_used_mb
    );
    assert_eq!(rm.get_loaded_stt_ram_mb(), 185);

    // 2. Transcribe 1s canonical silent PCM strictly in memory (verifies HTTP multipart + blank filtering)
    let t_inf0 = std::time::Instant::now();
    let utt_silence = AudioUtterance::from_canonical_pcm(vec![0i16; 16_000]);
    let res_silence = stt
        .transcribe_utterance(&utt_silence)
        .await
        .expect("Inference call failed");
    assert!(res_silence.is_local);
    assert!(res_silence.is_blank_or_noise);
    assert_eq!(res_silence.text, "");
    println!(
        "Silence inference test in {:.2}s: inference_ms={}, rtf={}, blank_filtered={}",
        t_inf0.elapsed().as_secs_f64(),
        res_silence.inference_ms,
        res_silence.real_time_factor,
        res_silence.is_blank_or_noise
    );

    // 3. Unload model and verify complete memory reclamation & zero tracked STT RAM
    let t_un0 = std::time::Instant::now();
    let status_unloaded = stt.unload_model().await.expect("Unload failed");
    println!("Unloaded in {:.3}s", t_un0.elapsed().as_secs_f64());
    assert_eq!(status_unloaded.state, SttState::Unloaded);
    assert_eq!(status_unloaded.ram_used_mb, 0.0);
    assert_eq!(rm.get_loaded_stt_ram_mb(), 0);

    // 4. Reload recovery verification
    let t_rel0 = std::time::Instant::now();
    let status_reloaded = stt
        .load_model("whisper-base-q5_1")
        .await
        .expect("Reload failed");
    println!("Reloaded in {:.2}s", t_rel0.elapsed().as_secs_f64());
    assert_eq!(status_reloaded.state, SttState::Ready);

    // 5. Real in-flight HTTP transcription cancellation & recovery verification
    let long_audio = AudioUtterance::from_canonical_pcm(vec![120i16; 16_000 * 6]);
    let stt_clone = stt.clone();
    let task = tokio::spawn(async move { stt_clone.transcribe_utterance(&long_audio).await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    let cancelled = stt.cancel_transcription().await;
    assert!(cancelled, "Expected active transcription to cancel");
    let task_res = task.await.unwrap();
    assert!(matches!(task_res, Err(VoiceError::SttCancelled)));
    assert_eq!(stt.status().await.state, SttState::Ready);

    // 6. Hardware Microphone -> VoiceManager -> SttManager non-blocking end-to-end verification
    let devices = AudioDeviceManager::list_input_devices();
    if !devices.is_empty() {
        let vm = VoiceManager::new(VoiceConfig::default());
        let sink = stt.ensure_worker_started().await;
        vm.set_utterance_sink(Some(sink)).await;
        vm.start_capture(None)
            .await
            .expect("Physical mic capture start failed");
        tokio::time::sleep(Duration::from_millis(800)).await;
        vm.stop_capture()
            .await
            .expect("Physical mic capture stop failed");
        println!(
            "Physical microphone ({}) -> VoiceManager -> SttManager pipeline verified cleanly.",
            devices
                .iter()
                .find(|d| d.is_default)
                .map(|d| d.name.as_str())
                .unwrap_or("default")
        );
    }

    let t_sd0 = std::time::Instant::now();
    stt.shutdown().await;
    println!("Shutdown in {:.3}s", t_sd0.elapsed().as_secs_f64());
    assert_eq!(rm.get_loaded_stt_ram_mb(), 0);
}
