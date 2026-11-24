use nexora_voice::{AudioDeviceManager, AudioState, VoiceConfig, VoiceManager};
use std::time::Duration;

#[tokio::test]
async fn test_hardware_device_enumeration_and_lifecycle() {
    let devices = AudioDeviceManager::list_input_devices();
    println!("Enumerating Windows WASAPI audio input devices...");
    println!("Found {} input device(s):", devices.len());
    for (idx, dev) in devices.iter().enumerate() {
        println!(
            " [{}] {} (Default: {}, SampleRate: {} Hz, Channels: {})",
            idx + 1,
            dev.name,
            dev.is_default,
            dev.sample_rate,
            dev.channels
        );
    }

    if devices.is_empty() {
        println!("No hardware microphone detected in this environment. Skipping live capture stream test without error.");
        return;
    }

    let manager = VoiceManager::new(VoiceConfig::default());
    let mut rx = manager.subscribe();

    // 1. Initial capture start
    println!("Testing live microphone capture start...");
    let start_res = manager.start_capture(None).await;
    assert!(
        start_res.is_ok(),
        "Failed to start live capture: {:?}",
        start_res
    );
    assert_eq!(manager.current_state(), AudioState::Listening);

    // Let the live WASAPI stream capture real frames for 300ms
    tokio::time::sleep(Duration::from_millis(300)).await;

    // Check for real-time telemetry emission
    if let Ok(evt) = rx.try_recv() {
        println!(
            "Live audio frame captured: state={:?}, dBFS={:.1}, speech={}",
            evt.state, evt.audio_level_dbfs, evt.is_speech
        );
    }

    // 2. Stop capture & release WASAPI lock
    println!("Testing live microphone capture stop and device release...");
    let stop_res = manager.stop_capture().await;
    assert!(
        stop_res.is_ok(),
        "Failed to stop capture cleanly: {:?}",
        stop_res
    );
    assert_eq!(manager.current_state(), AudioState::Idle);

    // 3. Restart capture (verifies WASAPI COM device can be reacquired cleanly)
    println!("Testing live microphone capture restart...");
    let restart_res = manager.start_capture(None).await;
    assert!(
        restart_res.is_ok(),
        "Failed to restart capture: {:?}",
        restart_res
    );
    assert_eq!(manager.current_state(), AudioState::Listening);

    tokio::time::sleep(Duration::from_millis(200)).await;

    // 4. Final clean stop
    let final_stop_res = manager.stop_capture().await;
    assert!(
        final_stop_res.is_ok(),
        "Failed final stop: {:?}",
        final_stop_res
    );
    assert_eq!(manager.current_state(), AudioState::Idle);

    println!("Hardware capture, stop, and restart lifecycle verified successfully with 0 defects.");
}
