use crate::error::{VoiceError, VoiceResult};
use crate::format::{f32_to_i16, CANONICAL_CHANNELS, CANONICAL_SAMPLE_RATE};

pub const WAV_HEADER_BYTES: usize = 44;
// Upper safety bound: 60 seconds @ 16kHz mono to prevent oversized memory allocation
pub const MAX_WAV_SAMPLES: usize = 16_000 * 60;

/// Encodes canonical 16-bit signed integer PCM samples strictly in memory as a standard RIFF/WAVE buffer.
/// No temporary files are written to disk.
pub fn encode_pcm16_wav_in_memory(
    samples: &[i16],
    sample_rate: u32,
    channels: u16,
) -> VoiceResult<Vec<u8>> {
    if samples.is_empty() {
        return Err(VoiceError::SttEngineError(
            "Cannot encode empty PCM audio buffer to WAV".to_string(),
        ));
    }
    if sample_rate == 0 || channels == 0 {
        return Err(VoiceError::UnsupportedFormat {
            sample_rate,
            channels,
        });
    }
    if samples.len() > MAX_WAV_SAMPLES * (channels as usize) {
        return Err(VoiceError::BufferOverflow {
            max_samples: MAX_WAV_SAMPLES,
        });
    }

    let bits_per_sample: u16 = 16;
    let byte_rate: u32 = sample_rate
        .saturating_mul(channels as u32)
        .saturating_mul((bits_per_sample / 8) as u32);
    let block_align: u16 = channels.saturating_mul(bits_per_sample / 8);
    let data_size: u32 = std::mem::size_of_val(samples) as u32;
    let riff_chunk_size: u32 = 36u32.saturating_add(data_size);

    let mut wav = Vec::with_capacity(WAV_HEADER_BYTES + data_size as usize);

    // RIFF header
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_chunk_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");

    // fmt subchunk
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // Subchunk1Size (16 for PCM)
    wav.extend_from_slice(&1u16.to_le_bytes()); // AudioFormat (1 = PCM)
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&bits_per_sample.to_le_bytes());

    // data subchunk
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_size.to_le_bytes());

    for &sample in samples {
        wav.extend_from_slice(&sample.to_le_bytes());
    }

    Ok(wav)
}

/// Converts normalized f32 [-1.0, 1.0] samples to canonical 16kHz mono 16-bit WAV bytes in memory.
pub fn encode_f32_canonical_wav_in_memory(samples: &[f32]) -> VoiceResult<Vec<u8>> {
    let i16_samples = f32_to_i16(samples);
    encode_pcm16_wav_in_memory(&i16_samples, CANONICAL_SAMPLE_RATE, CANONICAL_CHANNELS)
}

/// Constructs an RFC-7578 `multipart/form-data` request body in RAM for `whisper-server.exe /inference`.
pub fn build_whisper_multipart_body(
    wav_bytes: &[u8],
    language: &str,
    temperature: f32,
    response_format: &str,
) -> (String, Vec<u8>) {
    let boundary = format!("----NexoraStt{}", uuid::Uuid::new_v4().simple());
    let mut body = Vec::with_capacity(wav_bytes.len() + 1024);

    // Part 1: audio file buffer (in-memory)
    body.extend_from_slice(
        format!(
            "--{}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"utterance.wav\"\r\nContent-Type: audio/wav\r\n\r\n",
            boundary
        )
        .as_bytes(),
    );
    body.extend_from_slice(wav_bytes);
    body.extend_from_slice(b"\r\n");

    // Part 2: response_format
    body.extend_from_slice(
        format!(
            "--{}\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\n{}\r\n",
            boundary, response_format
        )
        .as_bytes(),
    );

    // Part 3: language ('auto', 'en', 'ta')
    body.extend_from_slice(
        format!(
            "--{}\r\nContent-Disposition: form-data; name=\"language\"\r\n\r\n{}\r\n",
            boundary, language
        )
        .as_bytes(),
    );

    // Part 4: temperature
    body.extend_from_slice(
        format!(
            "--{}\r\nContent-Disposition: form-data; name=\"temperature\"\r\n\r\n{:.2}\r\n",
            boundary, temperature
        )
        .as_bytes(),
    );

    // Part 5: temperature_inc (0.0 disables expensive multi-pass temperature fallback on CPU)
    body.extend_from_slice(
        format!(
            "--{}\r\nContent-Disposition: form-data; name=\"temperature_inc\"\r\n\r\n0.0\r\n",
            boundary
        )
        .as_bytes(),
    );

    // Closing boundary
    body.extend_from_slice(format!("--{}--\r\n", boundary).as_bytes());

    let content_type = format!("multipart/form-data; boundary={}", boundary);
    (content_type, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_pcm16_wav_header_and_payload() {
        let samples = vec![0i16, 16384, -16384, 32767];
        let wav = encode_pcm16_wav_in_memory(&samples, 16_000, 1).unwrap();

        assert_eq!(wav.len(), WAV_HEADER_BYTES + samples.len() * 2);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");

        let chunk_size = u32::from_le_bytes([wav[4], wav[5], wav[6], wav[7]]);
        assert_eq!(chunk_size, 36 + 8);

        let sample_rate = u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]);
        assert_eq!(sample_rate, 16_000);

        let channels = u16::from_le_bytes([wav[22], wav[23]]);
        assert_eq!(channels, 1);

        let data_bytes = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]);
        assert_eq!(data_bytes, 8);
    }

    #[test]
    fn test_encode_wav_rejects_empty_and_invalid_params() {
        let empty: Vec<i16> = Vec::new();
        assert!(encode_pcm16_wav_in_memory(&empty, 16_000, 1).is_err());

        let samples = vec![100i16; 10];
        assert!(encode_pcm16_wav_in_memory(&samples, 0, 1).is_err());
        assert!(encode_pcm16_wav_in_memory(&samples, 16_000, 0).is_err());
    }

    #[test]
    fn test_encode_f32_wav_roundtrip() {
        let f32_samples = vec![0.0f32; 1600];
        let wav = encode_f32_canonical_wav_in_memory(&f32_samples).unwrap();
        assert_eq!(wav.len(), WAV_HEADER_BYTES + 3200);
    }

    #[test]
    fn test_multipart_body_construction() {
        let wav = encode_pcm16_wav_in_memory(&[100i16, -100], 16_000, 1).unwrap();
        let (ct, body) = build_whisper_multipart_body(&wav, "ta", 0.0, "verbose_json");
        assert!(ct.starts_with("multipart/form-data; boundary=----NexoraStt"));
        let body_str = String::from_utf8_lossy(&body);
        assert!(body_str.contains("name=\"file\"; filename=\"utterance.wav\""));
        assert!(body_str.contains("name=\"language\"\r\n\r\nta\r\n"));
        assert!(body_str.contains("name=\"response_format\"\r\n\r\nverbose_json\r\n"));
    }
}
