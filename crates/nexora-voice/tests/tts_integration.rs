use nexora_ai::ResourceManager;
use nexora_voice::{
    calculate_rms_dbfs, i16_to_f32, TtsLanguage, TtsManager, TtsSpeakRequest, TtsState,
    TtsSynthesisBackend, WindowsOneCoreBackend,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[tokio::test]
async fn test_real_windows_onecore_voice_enumeration() {
    let backend = WindowsOneCoreBackend::new();
    let voices = backend
        .list_voices()
        .await
        .expect("Windows OneCore voice enumeration must succeed");

    println!("\n=== REAL WINDOWS ONECORE VOICES ({}) ===", voices.len());
    for v in &voices {
        println!(
            "  - {} | lang={} | gender={} | engine={} | en={} ta={} | id={}",
            v.name, v.language, v.gender, v.engine, v.is_english, v.is_tamil, v.id
        );
    }

    assert!(!voices.is_empty(), "Expected pre-installed Windows voices");
    assert!(
        voices.iter().any(|v| v.is_english),
        "Expected at least one offline English voice"
    );
    assert!(
        voices.iter().any(|v| v.is_tamil),
        "Expected Microsoft Valluvar Tamil voice in Windows OneCore"
    );
}

#[tokio::test]
async fn test_real_english_and_tamil_in_memory_synthesis_metrics() {
    let backend = WindowsOneCoreBackend::new();
    let voices = backend.list_voices().await.unwrap();

    let david = voices
        .iter()
        .find(|v| v.is_english && v.name.contains("David"))
        .or_else(|| voices.iter().find(|v| v.is_english))
        .expect("English voice required");

    let ravi = voices
        .iter()
        .find(|v| v.is_english && v.language == "en-IN")
        .unwrap_or(david);

    let valluvar = voices
        .iter()
        .find(|v| v.is_tamil)
        .expect("Tamil OneCore voice (Microsoft Valluvar) required");

    let cases = [
        (
            "English (en-US David)",
            david,
            "NEXORA AI offline speech synthesis is operating locally with zero cloud calls.",
        ),
        (
            "Indian English (en-IN)",
            ravi,
            "Local telemetry check on Ryzen 3 3300U completed cleanly.",
        ),
        (
            "Pure Tamil (ta-IN Valluvar)",
            valluvar,
            "வணக்கம், நான் நெக்ஸோரா உதவியாளர். இணைய இணைப்பு இல்லாமல் பேசுகிறேன்.",
        ),
        (
            "Mixed Tanglish via Valluvar",
            valluvar,
            "வணக்கம், NEXORA offline system status ready.",
        ),
        (
            "Tamil Unicode sent to English David (cross-script probe)",
            david,
            "வணக்கம் நண்பா",
        ),
    ];

    println!("\n=== REAL IN-MEMORY SYNTHESIS BENCHMARK ===");
    for (label, voice, text) in cases {
        let audio = backend
            .synthesize_to_pcm(text, &voice.id, 0)
            .await
            .unwrap_or_else(|e| panic!("Synthesis failed for {}: {:?}", label, e));

        let floats = i16_to_f32(&audio.samples);
        let rms_db = calculate_rms_dbfs(&floats);
        let peak_i16 = audio
            .samples
            .iter()
            .map(|s| s.unsigned_abs())
            .max()
            .unwrap_or(0);

        println!(
            "  [{}] voice='{}' synth={}ms audio={}ms sr={}Hz ch={} samples={} peak={} rms={:.1} dBFS",
            label,
            voice.name,
            audio.synthesis_ms,
            audio.duration_ms,
            audio.sample_rate,
            audio.channels,
            audio.samples.len(),
            peak_i16,
            rms_db
        );

        assert_eq!(audio.sample_rate, 22_050);
        assert_eq!(audio.channels, 1);

        // Expect audible signal for native script voices
        if !label.contains("cross-script") {
            assert!(
                audio.duration_ms >= 500,
                "{} audio duration unexpectedly short: {}ms",
                label,
                audio.duration_ms
            );
            assert!(
                peak_i16 > 500,
                "{} audio peak amplitude unexpectedly silent: {}",
                label,
                peak_i16
            );
            assert!(
                rms_db > -45.0,
                "{} RMS unexpectedly low: {:.1} dBFS",
                label,
                rms_db
            );
        }
    }
}

#[tokio::test]
async fn test_real_cpal_hardware_playback_and_lifecycle() {
    let rm = Arc::new(ResourceManager::new(4096, 3));
    let mgr = Arc::new(TtsManager::new(rm));

    let init_status = mgr.get_status().await;
    println!(
        "\n=== REAL HARDWARE OUTPUT DEVICE CHECK ===\n  device='{:?}' available={} voices={} en={} ta={}",
        init_status.playback_device_name,
        init_status.output_available,
        init_status.installed_voice_count,
        init_status.english_voice_available,
        init_status.tamil_voice_available
    );

    if !init_status.output_available {
        println!(
            "Skipping live CPAL speaker playback test because no active output device exists."
        );
        mgr.shutdown().await;
        return;
    }

    // 1. Short complete playback test
    let accepted = mgr
        .speak(TtsSpeakRequest {
            text: "NEXORA offline TTS ready.".to_string(),
            voice_id: None,
            language: Some(TtsLanguage::English),
            interrupt: false,
        })
        .await
        .expect("English speak request must enqueue");
    println!(
        "  Queued utt1={} voice='{}' lang={}",
        accepted.utterance_id, accepted.resolved_voice_name, accepted.resolved_language
    );

    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        let st = mgr.get_status().await;
        if st.state == TtsState::Idle && st.queued_count == 0 && st.active_utterance_id.is_none() {
            println!(
                "  utt1 completed cleanly: synth={}ms duration={}ms",
                st.last_synthesis_ms.unwrap_or(0),
                st.last_audio_duration_ms.unwrap_or(0)
            );
            break;
        }
        assert!(
            st.state != TtsState::Error,
            "Unexpected TTS error during playback: {:?}",
            st.last_error
        );
        assert!(
            Instant::now() < deadline,
            "Timed out waiting for utt1 playback"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // 2. Tamil auto-detection + live pause/resume + immediate mid-utterance stop
    let ta_accepted = mgr
        .speak(TtsSpeakRequest {
            text: "வணக்கம், இது நேரடி தமிழ் ஒலி சோதனை. கணினி ஆஃப்லைன் நிலையில் இயங்குகிறது.".to_string(),
            voice_id: None,
            language: Some(TtsLanguage::Auto),
            interrupt: false,
        })
        .await
        .expect("Tamil auto-route speak must enqueue");
    assert_eq!(ta_accepted.resolved_language, "ta-IN");
    println!(
        "  Queued Tamil utt2={} voice='{}'",
        ta_accepted.utterance_id, ta_accepted.resolved_voice_name
    );

    let mut reached_speaking = false;
    for _ in 0..40 {
        let st = mgr.get_status().await;
        if st.state == TtsState::Speaking {
            reached_speaking = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(reached_speaking, "utt2 should enter Speaking state");

    mgr.pause()
        .await
        .expect("Pause during playback must succeed");
    assert_eq!(mgr.get_status().await.state, TtsState::Paused);
    tokio::time::sleep(Duration::from_millis(120)).await;

    mgr.resume().await.expect("Resume from Paused must succeed");
    assert_eq!(mgr.get_status().await.state, TtsState::Speaking);
    tokio::time::sleep(Duration::from_millis(150)).await;

    let stop_started = Instant::now();
    mgr.stop().await.expect("Stop must succeed");
    let stop_elapsed = stop_started.elapsed();
    let after_stop = mgr.get_status().await;
    println!(
        "  utt2 mid-utterance stop completed in {}ms (state={:?})",
        stop_elapsed.as_millis(),
        after_stop.state
    );
    assert_eq!(after_stop.state, TtsState::Idle);
    assert!(
        stop_elapsed < Duration::from_millis(600),
        "Stop latency too slow: {:?}",
        stop_elapsed
    );

    mgr.shutdown().await;
}
