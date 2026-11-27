use crate::error::{AiError, AiResult};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;
use tokio::sync::{watch, RwLock};
use tracing::info;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelMetadata {
    pub id: String,
    pub name: String,
    pub family: String,
    pub parameter_count: String,
    pub quantization: String,
    pub format: String,
    pub file_name: String,
    pub file_size_bytes: u64,
    pub sha256: Option<String>,
    pub source_url: String,
    pub context_length: usize,
    pub ram_required_mb: usize,
    pub is_installed: bool,
    pub installed_path: Option<String>,
    pub is_active: bool,
    pub version: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Pending,
    Downloading,
    Verifying,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub model_id: String,
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
    pub percent: f32,
    pub speed_bytes_per_sec: u64,
    pub eta_seconds: u64,
    pub status: DownloadStatus,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageUsageReport {
    pub total_models_installed: usize,
    pub storage_used_bytes: u64,
    pub storage_used_mb: f64,
    pub storage_directory: String,
}

pub struct ModelManager {
    models_dir: PathBuf,
    auto_discovered: bool,
    client: Client,
    catalogue: RwLock<HashMap<String, ModelMetadata>>,
    active_downloads: RwLock<HashMap<String, DownloadProgress>>,
    cancellation_senders: RwLock<HashMap<String, watch::Sender<bool>>>,
    active_model_id: RwLock<String>,
}

fn resolve_default_models_dir() -> PathBuf {
    if let Ok(d) = std::env::var("NEXORA_MODELS_DIR") {
        return PathBuf::from(d);
    }
    if let Ok(d) = std::env::var("NEXORA_DATA_DIR") {
        return PathBuf::from(d).join("models");
    }
    for rel in [
        ".nexora/models",
        "../.nexora/models",
        "../../.nexora/models",
        "../../../.nexora/models",
    ] {
        let p = PathBuf::from(rel);
        if p.exists() {
            return p;
        }
    }
    if let Ok(app_data) = std::env::var("APPDATA") {
        let p = PathBuf::from(app_data)
            .join("nexora")
            .join("NEXORA AI")
            .join("data")
            .join("models");
        if fs::create_dir_all(&p).is_ok() {
            return p;
        }
    }
    PathBuf::from(".nexora/models")
}

impl ModelManager {
    pub fn new(models_dir: Option<PathBuf>) -> Self {
        let auto_discovered = models_dir.is_none();
        let dir = models_dir.unwrap_or_else(resolve_default_models_dir);

        let _ = fs::create_dir_all(&dir);

        let mut catalogue = HashMap::new();

        // 1. Llama 3.2 1B Instruct
        catalogue.insert(
            "llama-3.2-1b-instruct".to_string(),
            ModelMetadata {
                id: "llama-3.2-1b-instruct".to_string(),
                name: "Llama 3.2 1B Instruct".to_string(),
                family: "Llama 3.2".to_string(),
                parameter_count: "1.23B".to_string(),
                quantization: "Q4_K_M".to_string(),
                format: "GGUF".to_string(),
                file_name: "Llama-3.2-1B-Instruct-Q4_K_M.gguf".to_string(),
                file_size_bytes: 807_694_464,
                sha256: Some("6f85a640a97cf2bf5b8e764087b1e83da0fdb51d7c9fab7d0fece9385611df83".to_string()),
                source_url: "https://huggingface.co/bartowski/Llama-3.2-1B-Instruct-GGUF/resolve/main/Llama-3.2-1B-Instruct-Q4_K_M.gguf".to_string(),
                context_length: 4096,
                ram_required_mb: 1250,
                is_installed: false,
                installed_path: None,
                is_active: false,
                version: "1.0.0".to_string(),
                description: "Meta's highly optimized 1.2B parameter edge model with high instruction adherence and 4K context.".to_string(),
            },
        );

        // 2. Qwen 2.5 1.5B Instruct
        catalogue.insert(
            "qwen-2.5-1.5b-instruct".to_string(),
            ModelMetadata {
                id: "qwen-2.5-1.5b-instruct".to_string(),
                name: "Qwen 2.5 1.5B Instruct".to_string(),
                family: "Qwen 2.5".to_string(),
                parameter_count: "1.54B".to_string(),
                quantization: "Q4_K_M".to_string(),
                format: "GGUF".to_string(),
                file_name: "qwen2.5-1.5b-instruct-q4_k_m.gguf".to_string(),
                file_size_bytes: 1_117_320_736,
                sha256: Some("6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e".to_string()),
                source_url: "https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/qwen2.5-1.5b-instruct-q4_k_m.gguf".to_string(),
                context_length: 4096,
                ram_required_mb: 1650,
                is_installed: false,
                installed_path: None,
                is_active: false,
                version: "2.5.0".to_string(),
                description: "Alibaba's advanced small language model with outstanding coding and reasoning benchmarks.".to_string(),
            },
        );

        // 3. SmolLM2 1.7B Instruct
        catalogue.insert(
            "smollm2-1.7b-instruct".to_string(),
            ModelMetadata {
                id: "smollm2-1.7b-instruct".to_string(),
                name: "SmolLM2 1.7B Instruct".to_string(),
                family: "SmolLM2".to_string(),
                parameter_count: "1.71B".to_string(),
                quantization: "Q4_K_M".to_string(),
                format: "GGUF".to_string(),
                file_name: "smollm2-1.7b-instruct-q4_k_m.gguf".to_string(),
                file_size_bytes: 1_060_000_000,
                sha256: Some("91cb5a0728956e189d2d0b54378f45a0b7ef785c4e43f11f67fbaefbc78db191".to_string()),
                source_url: "https://huggingface.co/HuggingFaceTB/SmolLM2-1.7B-Instruct-GGUF/resolve/main/smollm2-1.7b-instruct-q4_k_m.gguf".to_string(),
                context_length: 2048,
                ram_required_mb: 1700,
                is_installed: false,
                installed_path: None,
                is_active: false,
                version: "2.0.0".to_string(),
                description: "HuggingFace's specialized lightweight model trained on diverse synthetic and educational corpora.".to_string(),
            },
        );

        let mgr = Self {
            models_dir: dir,
            auto_discovered,
            client: Client::builder()
                .timeout(std::time::Duration::from_secs(300))
                .build()
                .unwrap(),
            catalogue: RwLock::new(catalogue),
            active_downloads: RwLock::new(HashMap::new()),
            cancellation_senders: RwLock::new(HashMap::new()),
            active_model_id: RwLock::new("llama-3.2-1b-instruct".to_string()),
        };

        mgr.scan_installed_models();

        // Automatically select Qwen 2.5 1.5B (or any installed model) if default isn't installed
        if let Ok(cat) = mgr.catalogue.try_read() {
            let default_installed = cat
                .get("llama-3.2-1b-instruct")
                .map(|m| m.is_installed)
                .unwrap_or(false);
            if !default_installed {
                if let Some(qwen) = cat.get("qwen-2.5-1.5b-instruct").filter(|m| m.is_installed) {
                    if let Ok(mut active) = mgr.active_model_id.try_write() {
                        *active = qwen.id.clone();
                    }
                } else if let Some(first_installed) = cat.values().find(|m| m.is_installed) {
                    if let Ok(mut active) = mgr.active_model_id.try_write() {
                        *active = first_installed.id.clone();
                    }
                }
            }
        }

        mgr
    }

    /// Dynamically computes the estimated runtime RAM footprint (in MB)
    /// accounting for model weights, KV cache at the specified context window,
    /// compute graph scratch buffers, and runtime thread stack overhead.
    pub fn estimate_runtime_ram_mb(file_size_bytes: u64, n_ctx: usize) -> usize {
        let weights_mb = (file_size_bytes / (1024 * 1024)) as usize;
        // KV cache estimate: approx 80 KB per token for 1.5B 28-layer GGUF model
        let kv_cache_mb = (n_ctx * 80) / 1024;
        // llama.cpp compute graph, tensor scratch buffers, and runtime CRT: ~350 MB
        let runtime_overhead_mb = 350;
        weights_mb + kv_cache_mb + runtime_overhead_mb
    }

    pub fn scan_installed_models(&self) {
        let mut scan_dirs = vec![self.models_dir.clone()];
        if self.auto_discovered {
            if let Ok(exe_path) = std::env::current_exe() {
                if let Some(dir) = exe_path.parent() {
                    scan_dirs.push(dir.join("models"));
                }
            }
            if let Ok(profile) = std::env::var("USERPROFILE") {
                scan_dirs.push(PathBuf::from(profile).join(".nexora").join("models"));
            }
        }

        let mut installed_files = HashMap::new();
        for dir in scan_dirs {
            if !dir.exists() {
                continue;
            }
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file() {
                        if let Some(file_name) = path.file_name().and_then(|f| f.to_str()) {
                            installed_files
                                .entry(file_name.to_lowercase())
                                .or_insert(path);
                        }
                    }
                }
            }
        }

        let mut catalogue = match self.catalogue.try_write() {
            Ok(c) => c,
            Err(_) => return,
        };

        for model in catalogue.values_mut() {
            let fname_lower = model.file_name.to_lowercase();
            if let Some(path) = installed_files.get(&fname_lower) {
                model.is_installed = true;
                model.installed_path = Some(path.to_string_lossy().to_string());
            } else {
                model.is_installed = false;
                model.installed_path = None;
            }
        }
    }

    pub async fn list_models(&self) -> Vec<ModelMetadata> {
        let active_id = self.active_model_id.read().await.clone();
        let cat = self.catalogue.read().await;
        let mut list: Vec<ModelMetadata> = cat
            .values()
            .cloned()
            .map(|mut m| {
                m.is_active = m.id == active_id && m.is_installed;
                m
            })
            .collect();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        list
    }

    pub async fn get_model(&self, model_id: &str) -> Option<ModelMetadata> {
        let cat = self.catalogue.read().await;
        cat.get(model_id).cloned()
    }

    pub async fn set_active_model(&self, model_id: &str) -> AiResult<()> {
        let cat = self.catalogue.read().await;
        let model = cat.get(model_id).ok_or_else(|| {
            AiError::ModelNotFound(format!("Model '{}' not found in catalogue", model_id))
        })?;

        if !model.is_installed {
            return Err(AiError::Validation(format!(
                "Cannot activate model '{}': It is not installed.",
                model_id
            )));
        }

        let mut active = self.active_model_id.write().await;
        *active = model_id.to_string();
        info!("Activated local model '{}'", model_id);
        Ok(())
    }

    pub async fn get_active_model_id(&self) -> String {
        self.active_model_id.read().await.clone()
    }

    pub async fn download_model(
        &self,
        model_id: &str,
        progress_tx: Option<tokio::sync::mpsc::Sender<DownloadProgress>>,
    ) -> AiResult<PathBuf> {
        let (source_url, file_name, file_size_bytes, expected_sha) = {
            let cat = self.catalogue.read().await;
            let m = cat.get(model_id).ok_or_else(|| {
                AiError::ModelNotFound(format!("Model '{}' not found in catalogue", model_id))
            })?;
            (
                m.source_url.clone(),
                m.file_name.clone(),
                m.file_size_bytes,
                m.sha256.clone(),
            )
        };

        if !Self::is_verified_source(&source_url) {
            return Err(AiError::Validation(format!(
                "Security policy: Download source '{}' is not from a verified trusted domain.",
                source_url
            )));
        }

        let tmp_path = self.models_dir.join(format!("{}.tmp", file_name));
        let final_path = self.models_dir.join(&file_name);

        let (cancel_tx, cancel_rx) = watch::channel(false);
        {
            let mut senders = self.cancellation_senders.write().await;
            senders.insert(model_id.to_string(), cancel_tx);
        }

        let mut progress = DownloadProgress {
            model_id: model_id.to_string(),
            bytes_downloaded: 0,
            total_bytes: file_size_bytes,
            percent: 0.0,
            speed_bytes_per_sec: 0,
            eta_seconds: 0,
            status: DownloadStatus::Downloading,
            error_message: None,
        };

        {
            let mut downloads = self.active_downloads.write().await;
            downloads.insert(model_id.to_string(), progress.clone());
        }

        let mut resp = self.client.get(&source_url).send().await.map_err(|e| {
            AiError::ModelDownloadFailed(format!("Failed to connect to model source: {}", e))
        })?;

        let status = resp.status();
        if !status.is_success() {
            let err_text = resp.text().await.unwrap_or_default();
            return Err(AiError::ModelDownloadFailed(format!(
                "HTTP error {}: {}",
                status, err_text
            )));
        }

        if let Some(content_length) = resp.content_length() {
            progress.total_bytes = content_length;
        }

        let mut file = File::create(&tmp_path)?;
        let start_time = Instant::now();
        let mut last_update = Instant::now();

        while let Some(chunk) = resp.chunk().await.map_err(|e| {
            AiError::ModelDownloadFailed(format!("Error while streaming download chunks: {}", e))
        })? {
            if *cancel_rx.borrow() {
                let _ = fs::remove_file(&tmp_path);
                return Err(AiError::RequestCancelled);
            }

            file.write_all(&chunk)?;
            progress.bytes_downloaded += chunk.len() as u64;

            if last_update.elapsed() >= std::time::Duration::from_millis(250) {
                last_update = Instant::now();
                let elapsed_secs = start_time.elapsed().as_secs_f64().max(0.001);
                progress.speed_bytes_per_sec =
                    (progress.bytes_downloaded as f64 / elapsed_secs) as u64;
                progress.percent = if progress.total_bytes > 0 {
                    (progress.bytes_downloaded as f32 / progress.total_bytes as f32) * 100.0
                } else {
                    0.0
                };
                let remaining_bytes = progress
                    .total_bytes
                    .saturating_sub(progress.bytes_downloaded);
                if let Some(eta) = remaining_bytes.checked_div(progress.speed_bytes_per_sec) {
                    progress.eta_seconds = eta;
                }

                let mut downloads = self.active_downloads.write().await;
                downloads.insert(model_id.to_string(), progress.clone());
                if let Some(tx) = &progress_tx {
                    let _ = tx.send(progress.clone()).await;
                }
            }
        }

        file.flush()?;

        // Integrity verification
        if let Some(expected) = expected_sha {
            progress.status = DownloadStatus::Verifying;
            {
                let mut downloads = self.active_downloads.write().await;
                downloads.insert(model_id.to_string(), progress.clone());
            }

            let valid = Self::verify_checksum(&tmp_path, &expected)?;
            if !valid {
                let _ = fs::remove_file(&tmp_path);
                return Err(AiError::ModelChecksumMismatch {
                    model_id: model_id.to_string(),
                    expected,
                    actual: "corrupted_checksum".to_string(),
                });
            }
        }

        fs::rename(&tmp_path, &final_path)?;

        // Update installed status in catalogue
        {
            let mut cat = self.catalogue.write().await;
            if let Some(m) = cat.get_mut(model_id) {
                m.is_installed = true;
                m.installed_path = Some(final_path.to_string_lossy().to_string());
            }
        }

        progress.status = DownloadStatus::Completed;
        progress.percent = 100.0;
        {
            let mut downloads = self.active_downloads.write().await;
            downloads.insert(model_id.to_string(), progress.clone());
            if let Some(tx) = &progress_tx {
                let _ = tx.send(progress).await;
            }
        }

        info!(
            "Model '{}' downloaded and installed at {:?}",
            model_id, final_path
        );
        Ok(final_path)
    }

    pub async fn cancel_download(&self, model_id: &str) -> AiResult<()> {
        let mut senders = self.cancellation_senders.write().await;
        if let Some(tx) = senders.remove(model_id) {
            let _ = tx.send(true);
            info!("Cancelled download for model '{}'", model_id);
        }

        let mut downloads = self.active_downloads.write().await;
        if let Some(dl) = downloads.get_mut(model_id) {
            dl.status = DownloadStatus::Cancelled;
        }

        // Cleanup temporary partial file if it exists
        let cat = self.catalogue.read().await;
        if let Some(model) = cat.get(model_id) {
            let tmp_path = self.models_dir.join(format!("{}.tmp", model.file_name));
            let _ = fs::remove_file(tmp_path);
        }

        Ok(())
    }

    pub async fn get_download_progress(&self, model_id: &str) -> Option<DownloadProgress> {
        let downloads = self.active_downloads.read().await;
        downloads.get(model_id).cloned()
    }

    pub async fn remove_model(&self, model_id: &str) -> AiResult<()> {
        let mut cat = self.catalogue.write().await;
        let model = cat.get_mut(model_id).ok_or_else(|| {
            AiError::ModelNotFound(format!("Model '{}' not found in catalogue", model_id))
        })?;

        if let Some(path_str) = &model.installed_path {
            let path = PathBuf::from(path_str);
            if path.exists() {
                fs::remove_file(&path)?;
                info!("Deleted model file {:?}", path);
            }
        }

        model.is_installed = false;
        model.installed_path = None;
        model.is_active = false;

        Ok(())
    }

    pub async fn get_storage_usage(&self) -> StorageUsageReport {
        let cat = self.catalogue.read().await;
        let mut count = 0usize;
        let mut total_bytes = 0u64;

        for m in cat.values() {
            if m.is_installed {
                count += 1;
                if let Some(p) = &m.installed_path {
                    if let Ok(meta) = fs::metadata(p) {
                        total_bytes += meta.len();
                    } else {
                        total_bytes += m.file_size_bytes;
                    }
                }
            }
        }

        StorageUsageReport {
            total_models_installed: count,
            storage_used_bytes: total_bytes,
            storage_used_mb: (total_bytes as f64) / (1024.0 * 1024.0),
            storage_directory: self.models_dir.to_string_lossy().to_string(),
        }
    }

    /// Verifies that a model source is from a verified provider domain
    pub fn is_verified_source(url: &str) -> bool {
        url.starts_with("https://huggingface.co/")
            || url.starts_with("https://raw.githubusercontent.com/")
    }

    /// Verifies SHA-256 integrity of an existing file
    pub fn verify_checksum(path: &Path, expected_hex: &str) -> AiResult<bool> {
        let mut file = File::open(path)?;

        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 65536];

        loop {
            let bytes_read = file.read(&mut buffer)?;
            if bytes_read == 0 {
                break;
            }
            hasher.update(&buffer[..bytes_read]);
        }

        let result = hasher.finalize();
        let actual_hex = format!("{:x}", result);
        Ok(actual_hex.eq_ignore_ascii_case(expected_hex))
    }
}
