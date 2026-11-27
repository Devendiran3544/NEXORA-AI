use crate::error::{VoiceError, VoiceResult};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;
use tokio::sync::{watch, RwLock};
use tracing::{info, warn};

/// Official GGML little-endian magic header (`0x67676d6c` -> ASCII `"lmgg"`).
pub const GGML_MAGIC_BYTES: &[u8; 4] = b"lmgg";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttModelMetadata {
    pub id: String,
    pub name: String,
    pub family: String,
    pub quantization: String,
    pub file_name: String,
    pub file_size_bytes: u64,
    pub sha256: String,
    pub source_url: String,
    pub ram_required_mb: usize,
    pub supported_languages: Vec<String>,
    pub recommended_for: String,
    pub is_installed: bool,
    pub is_valid: bool,
    pub validation_error: Option<String>,
    pub installed_path: Option<String>,
    pub is_active: bool,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SttDownloadStatus {
    Pending,
    Downloading,
    Verifying,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttDownloadProgress {
    pub model_id: String,
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
    pub percent: f32,
    pub speed_bytes_per_sec: u64,
    pub eta_seconds: u64,
    pub status: SttDownloadStatus,
    pub error_message: Option<String>,
}

pub struct SttModelManager {
    models_dir: PathBuf,
    auto_discovered: bool,
    client: Client,
    catalogue: RwLock<HashMap<String, SttModelMetadata>>,
    active_downloads: RwLock<HashMap<String, SttDownloadProgress>>,
    cancellation_senders: RwLock<HashMap<String, watch::Sender<bool>>>,
    active_model_id: RwLock<Option<String>>,
}

impl SttModelManager {
    pub fn new(models_dir: Option<PathBuf>) -> Self {
        let auto_discovered = models_dir.is_none();
        let dir = models_dir.unwrap_or_else(|| {
            if let Ok(d) = std::env::var("NEXORA_STT_MODELS_DIR") {
                PathBuf::from(d)
            } else if let Ok(d) = std::env::var("NEXORA_MODELS_DIR") {
                PathBuf::from(d).join("stt")
            } else if let Ok(d) = std::env::var("NEXORA_DATA_DIR") {
                PathBuf::from(d).join("models").join("stt")
            } else {
                let mut resolved = None;
                for rel in [
                    ".nexora/models/stt",
                    "../.nexora/models/stt",
                    "../../.nexora/models/stt",
                    "../../../.nexora/models/stt",
                ] {
                    let p = PathBuf::from(rel);
                    if p.exists() {
                        resolved = Some(p);
                        break;
                    }
                }
                if resolved.is_none() {
                    if let Ok(app_data) = std::env::var("APPDATA") {
                        let p = PathBuf::from(app_data)
                            .join("nexora")
                            .join("NEXORA AI")
                            .join("data")
                            .join("models")
                            .join("stt");
                        if fs::create_dir_all(&p).is_ok() {
                            resolved = Some(p);
                        }
                    }
                }
                resolved.unwrap_or_else(|| PathBuf::from(".nexora/models/stt"))
            }
        });

        let _ = fs::create_dir_all(&dir);

        let mut catalogue = HashMap::new();

        // 1. Whisper Tiny Multilingual (Q5_1) - Ultra-lightweight CPU option
        catalogue.insert(
            "whisper-tiny-q5_1".to_string(),
            SttModelMetadata {
                id: "whisper-tiny-q5_1".to_string(),
                name: "Whisper Tiny Multilingual (Q5_1)".to_string(),
                family: "Whisper.cpp GGML".to_string(),
                quantization: "Q5_1".to_string(),
                file_name: "ggml-tiny-q5_1.bin".to_string(),
                file_size_bytes: 32_152_673,
                sha256: "818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7".to_string(),
                source_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny-q5_1.bin".to_string(),
                ram_required_mb: 120,
                supported_languages: vec!["en".to_string(), "ta".to_string(), "auto".to_string()],
                recommended_for: "Ultra-low memory & fastest English latency".to_string(),
                is_installed: false,
                is_valid: false,
                validation_error: None,
                installed_path: None,
                is_active: false,
                description: "Smallest 39M multilingual Whisper quantized model (~31 MB). Minimal RAM (~120 MB), lower Tamil script accuracy.".to_string(),
            },
        );

        // 2. Whisper Base Multilingual (Q5_1) - Recommended Balanced CPU Default
        catalogue.insert(
            "whisper-base-q5_1".to_string(),
            SttModelMetadata {
                id: "whisper-base-q5_1".to_string(),
                name: "Whisper Base Multilingual (Q5_1)".to_string(),
                family: "Whisper.cpp GGML".to_string(),
                quantization: "Q5_1".to_string(),
                file_name: "ggml-base-q5_1.bin".to_string(),
                file_size_bytes: 59_707_625,
                sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898".to_string(),
                source_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin".to_string(),
                ram_required_mb: 185,
                supported_languages: vec!["en".to_string(), "ta".to_string(), "auto".to_string()],
                recommended_for: "Recommended default for Ryzen 3 3300U CPU".to_string(),
                is_installed: false,
                is_valid: false,
                validation_error: None,
                installed_path: None,
                is_active: false,
                description: "74M parameter multilingual Q5_1 model (~57 MB disk, ~185 MB peak RAM). Runs smoothly alongside Qwen 2.5 1.5B.".to_string(),
            },
        );

        // 3. Whisper Small Multilingual (Q5_1) - High Accuracy Tamil & Code-Switching
        catalogue.insert(
            "whisper-small-q5_1".to_string(),
            SttModelMetadata {
                id: "whisper-small-q5_1".to_string(),
                name: "Whisper Small Multilingual (Q5_1)".to_string(),
                family: "Whisper.cpp GGML".to_string(),
                quantization: "Q5_1".to_string(),
                file_name: "ggml-small-q5_1.bin".to_string(),
                file_size_bytes: 190_085_487,
                sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb".to_string(),
                source_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin".to_string(),
                ram_required_mb: 480,
                supported_languages: vec!["en".to_string(), "ta".to_string(), "auto".to_string()],
                recommended_for: "Best offline Tamil & Tanglish accuracy on CPU".to_string(),
                is_installed: false,
                is_valid: false,
                validation_error: None,
                installed_path: None,
                is_active: false,
                description: "244M parameter quantized multilingual model (~181 MB disk, ~480 MB RAM). Stronger Tamil recognition with slower CPU decode.".to_string(),
            },
        );

        let mgr = Self {
            models_dir: dir,
            auto_discovered,
            client: Client::builder()
                .timeout(std::time::Duration::from_secs(600))
                .build()
                .unwrap(),
            catalogue: RwLock::new(catalogue),
            active_downloads: RwLock::new(HashMap::new()),
            cancellation_senders: RwLock::new(HashMap::new()),
            active_model_id: RwLock::new(None),
        };

        mgr.scan_installed_models();
        mgr
    }

    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    /// Ensures download URLs originate exclusively from verified upstream Hugging Face repository.
    pub fn is_verified_source(url: &str) -> bool {
        url.starts_with("https://huggingface.co/ggerganov/whisper.cpp/")
    }

    /// Validates GGML binary magic bytes (`lmgg`) and guards against truncated/incomplete files.
    pub fn validate_ggml_file(path: &Path, expected_size_bytes: u64) -> VoiceResult<()> {
        if !path.exists() {
            return Err(VoiceError::SttModelNotInstalled(format!(
                "Model file missing at {:?}",
                path
            )));
        }

        let meta = fs::metadata(path).map_err(|e| {
            VoiceError::SttModelCorrupted(format!("Failed to inspect model file: {}", e))
        })?;

        let actual_size = meta.len();
        if actual_size < 16 {
            return Err(VoiceError::SttModelCorrupted(format!(
                "Model file {:?} is empty or truncated ({} bytes)",
                path, actual_size
            )));
        }

        if expected_size_bytes > 0 {
            let min_acceptable = (expected_size_bytes * 95) / 100;
            if actual_size < min_acceptable {
                return Err(VoiceError::SttModelCorrupted(format!(
                    "Incomplete model file {:?}: expected ~{} bytes, found {} bytes",
                    path, expected_size_bytes, actual_size
                )));
            }
        }

        let mut f = File::open(path).map_err(|e| {
            VoiceError::SttModelCorrupted(format!("Cannot open model file {:?}: {}", path, e))
        })?;
        let mut magic = [0u8; 4];
        f.read_exact(&mut magic).map_err(|e| {
            VoiceError::SttModelCorrupted(format!("Cannot read GGML header: {}", e))
        })?;

        if &magic != GGML_MAGIC_BYTES {
            return Err(VoiceError::SttModelCorrupted(format!(
                "Invalid GGML header magic in {:?}: expected {:?}, found {:?}",
                path, GGML_MAGIC_BYTES, magic
            )));
        }

        Ok(())
    }

    /// Computes and verifies SHA-256 checksum of an on-disk model file.
    pub fn verify_sha256(path: &Path, expected_hex: &str) -> VoiceResult<(bool, String)> {
        let mut file = File::open(path).map_err(|e| {
            VoiceError::SttModelCorrupted(format!("Failed to open model for verification: {}", e))
        })?;

        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 65536];
        loop {
            let bytes_read = file.read(&mut buffer).map_err(|e| {
                VoiceError::SttModelCorrupted(format!("Failed reading model bytes: {}", e))
            })?;
            if bytes_read == 0 {
                break;
            }
            hasher.update(&buffer[..bytes_read]);
        }

        let actual_hex = format!("{:x}", hasher.finalize());
        let matches = actual_hex.eq_ignore_ascii_case(expected_hex);
        Ok((matches, actual_hex))
    }

    /// Re-scans the local STT models directory and refreshes installed + integrity flags.
    /// Does NOT download anything automatically.
    pub fn scan_installed_models(&self) {
        let mut scan_dirs = vec![self.models_dir.clone()];
        if self.auto_discovered {
            if let Ok(exe_path) = std::env::current_exe() {
                if let Some(dir) = exe_path.parent() {
                    scan_dirs.push(dir.join("models").join("stt"));
                }
            }
            if let Ok(profile) = std::env::var("USERPROFILE") {
                scan_dirs.push(
                    PathBuf::from(profile)
                        .join(".nexora")
                        .join("models")
                        .join("stt"),
                );
            }
        }

        let mut installed_files = HashMap::new();
        for dir in scan_dirs {
            if !dir.exists() {
                continue;
            }
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    if let Some(name) = path.file_name().and_then(|f| f.to_str()) {
                        installed_files.entry(name.to_lowercase()).or_insert(path);
                    }
                }
            }
        }

        let mut cat = match self.catalogue.try_write() {
            Ok(c) => c,
            Err(_) => return,
        };

        for model in cat.values_mut() {
            if let Some(path) = installed_files.get(&model.file_name.to_lowercase()) {
                model.is_installed = true;
                model.installed_path = Some(path.to_string_lossy().to_string());
                match Self::validate_ggml_file(path, model.file_size_bytes) {
                    Ok(()) => {
                        model.is_valid = true;
                        model.validation_error = None;
                    }
                    Err(e) => {
                        model.is_valid = false;
                        model.validation_error = Some(e.to_string());
                    }
                }
            } else {
                model.is_installed = false;
                model.is_valid = false;
                model.validation_error = None;
                model.installed_path = None;
            }
        }
    }

    pub async fn list_models(&self) -> Vec<SttModelMetadata> {
        self.scan_installed_models();
        let active_id = self.active_model_id.read().await.clone();
        let cat = self.catalogue.read().await;
        let mut list: Vec<SttModelMetadata> = cat
            .values()
            .cloned()
            .map(|mut m| {
                m.is_active = active_id.as_deref() == Some(m.id.as_str()) && m.is_valid;
                m
            })
            .collect();
        list.sort_by_key(|m| m.file_size_bytes);
        list
    }

    pub async fn get_model(&self, model_id: &str) -> Option<SttModelMetadata> {
        self.scan_installed_models();
        let active_id = self.active_model_id.read().await.clone();
        let cat = self.catalogue.read().await;
        cat.get(model_id).cloned().map(|mut m| {
            m.is_active = active_id.as_deref() == Some(m.id.as_str()) && m.is_valid;
            m
        })
    }

    pub async fn set_active_model_id(&self, model_id: Option<String>) {
        let mut guard = self.active_model_id.write().await;
        *guard = model_id;
    }

    pub async fn get_active_model_id(&self) -> Option<String> {
        self.active_model_id.read().await.clone()
    }

    /// Validates that an installed model exists, is uncorrupted, and matches its trusted checksum before loading.
    pub async fn verify_before_load(&self, model_id: &str) -> VoiceResult<SttModelMetadata> {
        let model = self.get_model(model_id).await.ok_or_else(|| {
            VoiceError::SttModelNotFound(format!("STT model '{}' not in catalogue", model_id))
        })?;

        if !model.is_installed {
            return Err(VoiceError::SttModelNotInstalled(format!(
                "STT model '{}' is not downloaded. Please initiate download in Settings.",
                model.name
            )));
        }

        let path_str = model
            .installed_path
            .as_ref()
            .ok_or_else(|| VoiceError::SttModelNotInstalled(model.name.clone()))?;
        let path = PathBuf::from(path_str);

        Self::validate_ggml_file(&path, model.file_size_bytes)?;

        if !model.sha256.is_empty() {
            let (ok, actual) = Self::verify_sha256(&path, &model.sha256)?;
            if !ok {
                return Err(VoiceError::SttChecksumMismatch {
                    model_id: model.id,
                    expected: model.sha256,
                    actual,
                });
            }
        }

        Ok(model)
    }

    /// Explicitly user-initiated download of an STT model with live progress streaming and SHA-256 verification.
    pub async fn download_model(
        &self,
        model_id: &str,
        offline_only_mode: bool,
        progress_tx: Option<tokio::sync::mpsc::Sender<SttDownloadProgress>>,
    ) -> VoiceResult<PathBuf> {
        if offline_only_mode {
            return Err(VoiceError::SttPrivacyViolation(
                "Offline-Only privacy mode is enabled. Disable Offline-Only mode temporarily to download STT model weights.".to_string(),
            ));
        }

        let (source_url, file_name, file_size_bytes, expected_sha) = {
            let cat = self.catalogue.read().await;
            let m = cat.get(model_id).ok_or_else(|| {
                VoiceError::SttModelNotFound(format!(
                    "STT model '{}' not found in catalogue",
                    model_id
                ))
            })?;
            (
                m.source_url.clone(),
                m.file_name.clone(),
                m.file_size_bytes,
                m.sha256.clone(),
            )
        };

        if !Self::is_verified_source(&source_url) {
            return Err(VoiceError::SttPrivacyViolation(format!(
                "Untrusted STT download domain rejected: {}",
                source_url
            )));
        }

        fs::create_dir_all(&self.models_dir).map_err(|e| {
            VoiceError::SttDownloadFailed(format!("Failed to create STT model directory: {}", e))
        })?;

        let tmp_path = self.models_dir.join(format!("{}.tmp", file_name));
        let final_path = self.models_dir.join(&file_name);

        let (cancel_tx, cancel_rx) = watch::channel(false);
        {
            let mut senders = self.cancellation_senders.write().await;
            senders.insert(model_id.to_string(), cancel_tx);
        }

        let mut progress = SttDownloadProgress {
            model_id: model_id.to_string(),
            bytes_downloaded: 0,
            total_bytes: file_size_bytes,
            percent: 0.0,
            speed_bytes_per_sec: 0,
            eta_seconds: 0,
            status: SttDownloadStatus::Downloading,
            error_message: None,
        };

        {
            let mut dl = self.active_downloads.write().await;
            dl.insert(model_id.to_string(), progress.clone());
        }
        if let Some(tx) = &progress_tx {
            let _ = tx.send(progress.clone()).await;
        }

        let mut resp = match self.client.get(&source_url).send().await {
            Ok(r) => r,
            Err(e) => {
                let err_msg = format!("Failed to reach model host: {}", e);
                self.record_download_failure(model_id, &mut progress, &err_msg, &progress_tx)
                    .await;
                return Err(VoiceError::SttDownloadFailed(err_msg));
            }
        };

        let status = resp.status();
        if !status.is_success() {
            let err_msg = format!("HTTP error {}: failed to download model", status);
            self.record_download_failure(model_id, &mut progress, &err_msg, &progress_tx)
                .await;
            return Err(VoiceError::SttDownloadFailed(err_msg));
        }

        if let Some(len) = resp.content_length() {
            progress.total_bytes = len;
        }

        let mut file = File::create(&tmp_path).map_err(|e| {
            VoiceError::SttDownloadFailed(format!("Failed creating temporary file: {}", e))
        })?;

        let start_time = Instant::now();
        let mut last_update = Instant::now();

        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| VoiceError::SttDownloadFailed(format!("Download stream error: {}", e)))?
        {
            if *cancel_rx.borrow() {
                drop(file);
                let _ = fs::remove_file(&tmp_path);
                progress.status = SttDownloadStatus::Cancelled;
                let mut dl = self.active_downloads.write().await;
                dl.insert(model_id.to_string(), progress.clone());
                if let Some(tx) = &progress_tx {
                    let _ = tx.send(progress).await;
                }
                return Err(VoiceError::SttCancelled);
            }

            file.write_all(&chunk).map_err(|e| {
                VoiceError::SttDownloadFailed(format!("Failed writing model chunk: {}", e))
            })?;
            progress.bytes_downloaded += chunk.len() as u64;

            if last_update.elapsed() >= std::time::Duration::from_millis(200) {
                last_update = Instant::now();
                let elapsed = start_time.elapsed().as_secs_f64().max(0.001);
                progress.speed_bytes_per_sec = (progress.bytes_downloaded as f64 / elapsed) as u64;
                progress.percent = if progress.total_bytes > 0 {
                    (progress.bytes_downloaded as f32 / progress.total_bytes as f32) * 100.0
                } else {
                    0.0
                };
                let remaining = progress
                    .total_bytes
                    .saturating_sub(progress.bytes_downloaded);
                if let Some(eta) = remaining.checked_div(progress.speed_bytes_per_sec) {
                    progress.eta_seconds = eta;
                }

                let mut dl = self.active_downloads.write().await;
                dl.insert(model_id.to_string(), progress.clone());
                if let Some(tx) = &progress_tx {
                    let _ = tx.send(progress.clone()).await;
                }
            }
        }

        file.flush().map_err(|e| {
            VoiceError::SttDownloadFailed(format!("Failed flushing model file: {}", e))
        })?;
        drop(file);

        // Step 2: Checksum + GGML Integrity Verification
        progress.status = SttDownloadStatus::Verifying;
        progress.percent = 100.0;
        {
            let mut dl = self.active_downloads.write().await;
            dl.insert(model_id.to_string(), progress.clone());
        }
        if let Some(tx) = &progress_tx {
            let _ = tx.send(progress.clone()).await;
        }

        if let Err(e) = Self::validate_ggml_file(&tmp_path, file_size_bytes) {
            let _ = fs::remove_file(&tmp_path);
            let msg = e.to_string();
            self.record_download_failure(model_id, &mut progress, &msg, &progress_tx)
                .await;
            return Err(e);
        }

        if !expected_sha.is_empty() {
            let (valid, actual) = Self::verify_sha256(&tmp_path, &expected_sha)?;
            if !valid {
                let _ = fs::remove_file(&tmp_path);
                let msg = format!(
                    "SHA-256 mismatch: expected {}, got {}",
                    expected_sha, actual
                );
                self.record_download_failure(model_id, &mut progress, &msg, &progress_tx)
                    .await;
                return Err(VoiceError::SttChecksumMismatch {
                    model_id: model_id.to_string(),
                    expected: expected_sha,
                    actual,
                });
            }
        }

        if final_path.exists() {
            let _ = fs::remove_file(&final_path);
        }
        fs::rename(&tmp_path, &final_path).map_err(|e| {
            VoiceError::SttDownloadFailed(format!("Failed finalizing model file: {}", e))
        })?;

        self.scan_installed_models();

        progress.status = SttDownloadStatus::Completed;
        progress.percent = 100.0;
        {
            let mut dl = self.active_downloads.write().await;
            dl.insert(model_id.to_string(), progress.clone());
        }
        if let Some(tx) = &progress_tx {
            let _ = tx.send(progress).await;
        }

        let mut senders = self.cancellation_senders.write().await;
        senders.remove(model_id);

        info!(
            "STT model '{}' installed and verified at {:?}",
            model_id, final_path
        );
        Ok(final_path)
    }

    async fn record_download_failure(
        &self,
        model_id: &str,
        progress: &mut SttDownloadProgress,
        msg: &str,
        progress_tx: &Option<tokio::sync::mpsc::Sender<SttDownloadProgress>>,
    ) {
        warn!("STT download failed for '{}': {}", model_id, msg);
        progress.status = SttDownloadStatus::Failed;
        progress.error_message = Some(msg.to_string());
        let mut dl = self.active_downloads.write().await;
        dl.insert(model_id.to_string(), progress.clone());
        if let Some(tx) = progress_tx {
            let _ = tx.send(progress.clone()).await;
        }
    }

    pub async fn cancel_download(&self, model_id: &str) -> VoiceResult<()> {
        let mut senders = self.cancellation_senders.write().await;
        if let Some(tx) = senders.remove(model_id) {
            let _ = tx.send(true);
            info!("Cancelled STT model download '{}'", model_id);
        }

        let mut dl = self.active_downloads.write().await;
        if let Some(p) = dl.get_mut(model_id) {
            p.status = SttDownloadStatus::Cancelled;
        }

        let cat = self.catalogue.read().await;
        if let Some(model) = cat.get(model_id) {
            let tmp_path = self.models_dir.join(format!("{}.tmp", model.file_name));
            let _ = fs::remove_file(tmp_path);
        }

        Ok(())
    }

    pub async fn get_download_progress(&self, model_id: &str) -> Option<SttDownloadProgress> {
        let dl = self.active_downloads.read().await;
        dl.get(model_id).cloned()
    }

    pub async fn remove_model(&self, model_id: &str) -> VoiceResult<()> {
        let cat = self.catalogue.read().await;
        let model = cat.get(model_id).ok_or_else(|| {
            VoiceError::SttModelNotFound(format!("STT model '{}' not found", model_id))
        })?;
        let file_name = model.file_name.clone();
        drop(cat);

        let path = self.models_dir.join(&file_name);
        if path.exists() {
            fs::remove_file(&path).map_err(|e| {
                VoiceError::SttEngineError(format!("Failed deleting STT model {:?}: {}", path, e))
            })?;
            info!("Removed STT model at {:?}", path);
        }

        let tmp = self.models_dir.join(format!("{}.tmp", file_name));
        let _ = fs::remove_file(tmp);

        let active = self.active_model_id.read().await.clone();
        if active.as_deref() == Some(model_id) {
            self.set_active_model_id(None).await;
        }

        self.scan_installed_models();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_stt_catalogue_has_quantized_multilingual_models_and_no_autodownload() {
        let temp_dir =
            std::env::temp_dir().join(format!("nexora_stt_cat_{}", uuid::Uuid::new_v4()));
        let mgr = SttModelManager::new(Some(temp_dir.clone()));

        let models = mgr.list_models().await;
        assert_eq!(models.len(), 3);
        assert!(models.iter().all(|m| !m.is_installed && !m.is_active));
        assert!(models.iter().any(|m| m.id == "whisper-base-q5_1"));
        assert!(models.iter().any(|m| m.id == "whisper-tiny-q5_1"));
        assert!(models.iter().any(|m| m.id == "whisper-small-q5_1"));

        // Verify empty dir stays empty (zero automatic download)
        let files_count = fs::read_dir(&temp_dir).unwrap().count();
        assert_eq!(files_count, 0);

        let _ = fs::remove_dir_all(temp_dir);
    }

    #[tokio::test]
    async fn test_stt_corrupted_and_truncated_model_detection() {
        let temp_dir =
            std::env::temp_dir().join(format!("nexora_stt_corrupt_{}", uuid::Uuid::new_v4()));
        let _ = fs::create_dir_all(&temp_dir);

        let mgr = SttModelManager::new(Some(temp_dir.clone()));
        let model_path = temp_dir.join("ggml-tiny-q5_1.bin");

        // 1. Invalid magic header
        {
            let mut f = File::create(&model_path).unwrap();
            f.write_all(b"NOT_A_GGML_MODEL_HEADER_CONTENT").unwrap();
        }
        let res = mgr.verify_before_load("whisper-tiny-q5_1").await;
        assert!(matches!(res, Err(VoiceError::SttModelCorrupted(_))));

        // 2. Valid magic but truncated file size
        {
            let mut f = File::create(&model_path).unwrap();
            f.write_all(b"lmgg\x01\x00\x00\x00truncated_payload")
                .unwrap();
        }
        let models = mgr.list_models().await;
        let tiny = models.iter().find(|m| m.id == "whisper-tiny-q5_1").unwrap();
        assert!(tiny.is_installed);
        assert!(!tiny.is_valid);
        assert!(tiny.validation_error.is_some());

        let load_check = mgr.verify_before_load("whisper-tiny-q5_1").await;
        assert!(matches!(load_check, Err(VoiceError::SttModelCorrupted(_))));

        let _ = fs::remove_dir_all(temp_dir);
    }

    #[tokio::test]
    async fn test_stt_download_rejected_in_offline_only_mode() {
        let temp_dir =
            std::env::temp_dir().join(format!("nexora_stt_priv_{}", uuid::Uuid::new_v4()));
        let mgr = SttModelManager::new(Some(temp_dir.clone()));

        let res = mgr.download_model("whisper-base-q5_1", true, None).await;
        assert!(matches!(res, Err(VoiceError::SttPrivacyViolation(_))));

        let _ = fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_stt_sha256_and_source_verification() {
        assert!(SttModelManager::is_verified_source(
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin"
        ));
        assert!(!SttModelManager::is_verified_source(
            "https://evil.example.com/ggml-base-q5_1.bin"
        ));

        let temp_file = std::env::temp_dir().join(format!("ck_{}.bin", uuid::Uuid::new_v4()));
        let data = b"lmgg_sample_checksum_data";
        fs::write(&temp_file, data).unwrap();

        let mut hasher = Sha256::new();
        hasher.update(data);
        let expected = format!("{:x}", hasher.finalize());

        let (ok, actual) = SttModelManager::verify_sha256(&temp_file, &expected).unwrap();
        assert!(ok);
        assert_eq!(actual, expected);

        let (fail_ok, _) = SttModelManager::verify_sha256(&temp_file, "0000deadbeef").unwrap();
        assert!(!fail_ok);

        let _ = fs::remove_file(temp_file);
    }
}
