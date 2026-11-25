use nexora_ai::ResourceManager;
use nexora_voice::{
    AudioDeviceManager, AudioUtterance, BargeInConfig, BargeInEnvironmentMode, ConversationManager,
    ConversationState, SttLanguage, SttManager, SttModelManager, TtsLanguage, TtsSpeakRequest,
    TtsState, VoiceConfig, VoiceManager, WhisperServerBackend,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn resolve_workspace_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

#[tokio::test]
async fn test_hardware_barge_in_lifecycle_and_rapid_tts_cancellation() {
    let input_devices = AudioDeviceManager::list_input_devices();
    println!("\n=== PHASE 3.5 HARDWARE BARGE-IN INTEGRATION CHECK ===");
    println!("Input devices found: {}", input_devices.len());
    for d in &input_devices {
        println!(
            "  - mic='{}' default={} sr={}Hz ch={}",
            d.name, d.is_default, d.sample_rate, d.channels
        );
    }

    let rm = Arc::new(ResourceManager::new(4096, 3));
    let vm = Arc::new(VoiceManager::new(VoiceConfig::default()));
    let tts = Arc::new(nexora_voice::TtsManager::new(rm.clone()));
    let root = resolve_workspace_root();
    let models_dir = root.join(".nexora/models/stt");
    let bin_path = root.join("services/ai_sidecar/bin/whisper/whisper-server.exe");
    let mm = Arc::new(SttModelManager::new(Some(models_dir)));
    let stt = Arc::new(SttManager::with_backend(
        mm,
        rm.clone(),
        Arc::new(WhisperServerBackend::new(Some(bin_path))),
    ));

    let conv = Arc::new(ConversationManager::new(
        vm.clone(),
        tts.clone(),
        stt.clone(),
        rm.clone(),
    ));

    let tts_init = tts.get_status().await;
    println!(
        "Output device: {:?} available={}",
        tts_init.playback_device_name, tts_init.output_available
    );

    if input_devices.is_empty() || !tts_init.output_available {
        println!(
            "Skipping live mic+speaker hardware barge-in test (mic_count={}, speaker_avail={}).",
            input_devices.len(),
            tts_init.output_available
        );
        conv.shutdown().await;
        return;
    }

    // Configure Speaker-aware barge-in gating when testing with external speakers/combo dongle
    conv.update_barge_in_config(BargeInConfig {
        enabled: true,
        sensitivity: 0.45,
        environment_mode: BargeInEnvironmentMode::Speaker,
        echo_tail_suppression_ms: 350,
        post_interrupt_cooldown_ms: 600,
    })
    .await;

    // Start live Listening conversation session on real hardware microphone
    let start_st = conv
        .start_conversation(None)
        .await
        .expect("Failed starting hardware voice conversation");
    assert_eq!(start_st.state, ConversationState::Listening);

    // Let ambient mic capture run cleanly for 400ms
    tokio::time::sleep(Duration::from_millis(400)).await;

    // Run 2 cycles of live Windows OneCore CPAL playback + immediate barge-in cancellation
    let mut cycle_failures: Vec<String> = Vec::new();
    for cycle in 1..=2 {
        let base_interrupts = conv.status().await.interruption_count;
        conv.speak(TtsSpeakRequest {
            text: format!(
                "Cycle {}: NEXORA AI offline voice playback with continuous barge-in monitoring active.",
                cycle
            ),
            voice_id: None,
            language: Some(TtsLanguage::English),
            interrupt: false,
        })
        .await
        .expect("Speak must enqueue");

        // Wait for real CPAL playback to enter Speaking
        let mut entered_speaking = false;
        for _ in 0..80 {
            if tts.get_status().await.state == TtsState::Speaking {
                entered_speaking = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        if !entered_speaking {
            cycle_failures.push(format!("Cycle {}: TTS did not reach Speaking", cycle));
            break;
        }

        // Hold brief ambient playback window (250ms) before triggering interruption
        tokio::time::sleep(Duration::from_millis(250)).await;

        let t0 = Instant::now();
        vm.barge_in_notifier().notify_one();

        for _ in 0..60 {
            let st = conv.status().await;
            if st.interruption_count > base_interrupts
                && tts.get_status().await.state == TtsState::Idle
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        let cancel_elapsed = t0.elapsed().as_millis() as u64;
        let tts_state = tts.get_status().await.state;
        let st = conv.status().await;
        println!(
            "  Cycle {}: TTS cancelled cleanly in {}ms (reported={}ms, state={:?}, audio={:?}, suppressed={})",
            cycle,
            cancel_elapsed,
            st.last_interruption_latency_ms.unwrap_or(0),
            st.state,
            st.audio_state,
            st.false_trigger_suppressed_count
        );
        if tts_state != TtsState::Idle {
            cycle_failures.push(format!(
                "Cycle {}: TTS state {:?} != Idle",
                cycle, tts_state
            ));
        }
        if cancel_elapsed >= 300 {
            cycle_failures.push(format!(
                "Real CPAL hardware cancellation exceeded 300ms ceiling: {}ms",
                cancel_elapsed
            ));
        }
        if st.state != ConversationState::Listening {
            cycle_failures.push(format!(
                "Cycle {}: Conv state {:?} != Listening",
                cycle, st.state
            ));
        }
    }

    // Verify stop & restart lifecycle stability with zero leaked handles/threads
    let stop_st = conv.stop_conversation().await.unwrap();
    let audio_idle = vm.current_state() == nexora_voice::AudioState::Idle;

    let restart_st = conv.start_conversation(None).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;

    conv.shutdown().await;
    let final_state = conv.current_state();

    assert!(cycle_failures.is_empty(), "{}", cycle_failures.join("; "));
    assert_eq!(stop_st.state, ConversationState::Idle);
    assert!(audio_idle);
    assert_eq!(restart_st.state, ConversationState::Listening);
    assert_eq!(final_state, ConversationState::Idle);
}

#[tokio::test]
async fn test_interrupted_pcm_pipeline_with_real_whisper_server_if_available() {
    let root = resolve_workspace_root();
    let bin_path = root.join("services/ai_sidecar/bin/whisper/whisper-server.exe");
    let models_dir = root.join(".nexora/models/stt");
    let base_model = models_dir.join("ggml-base-q5_1.bin");

    if !bin_path.exists() || !base_model.exists() {
        println!(
            "Skipping real whisper-server interruption STT integration (binary/model missing)."
        );
        return;
    }

    let rm = Arc::new(ResourceManager::new(2048, 3));
    let vm = Arc::new(VoiceManager::default());
    let tts = Arc::new(nexora_voice::TtsManager::new(rm.clone()));
    let mm = Arc::new(SttModelManager::new(Some(models_dir)));
    let stt = Arc::new(SttManager::with_backend(
        mm,
        rm.clone(),
        Arc::new(WhisperServerBackend::new(Some(bin_path))),
    ));
    stt.update_config(Some(SttLanguage::English), None, Some(true), Some(3))
        .await;
    stt.load_model("whisper-base-q5_1")
        .await
        .expect("Failed loading whisper-base-q5_1");

    let conv = Arc::new(ConversationManager::new(vm, tts, stt.clone(), rm));
    conv.ensure_started().await;

    // Feed real OneCore-synthesized English phrase marked as interruption PCM resampled from 22.05k -> 16kHz
    let voices =
        nexora_voice::TtsSynthesisBackend::list_voices(&nexora_voice::WindowsOneCoreBackend::new())
            .await
            .unwrap();
    if let Some(en_voice) = voices.iter().find(|v| v.is_english) {
        let audio = nexora_voice::TtsSynthesisBackend::synthesize_to_pcm(
            &nexora_voice::WindowsOneCoreBackend::new(),
            "Stop reading now.",
            &en_voice.id,
            0,
        )
        .await
        .unwrap();
        let f_in = nexora_voice::i16_to_f32(&audio.samples);
        let mut resampler = nexora_voice::AudioResampler::new(audio.sample_rate, 16_000);
        let f_16k = resampler.process(&f_in);
        let pcm_16k = nexora_voice::f32_to_i16(&f_16k);

        let utt = AudioUtterance::from_interruption_pcm(pcm_16k);
        let utt_dup = utt.clone();
        let stt_res = conv
            .process_captured_utterance(utt)
            .await
            .expect("Interrupted speech STT must succeed")
            .expect("Expected transcription result");

        println!(
            "Real OneCore->16kHz->Whisper interruption STT result: text={:?} lang={} inf={}ms local={}",
            stt_res.text, stt_res.language, stt_res.inference_ms, stt_res.is_local
        );
        assert!(stt_res.is_local);
        assert!(!stt_res.text.is_empty());

        // Verify exact duplicate utterance ID is ignored
        let dup_res = conv.process_captured_utterance(utt_dup).await.unwrap();
        assert!(dup_res.is_none());
    }

    conv.shutdown().await;
    stt.shutdown().await;
}
