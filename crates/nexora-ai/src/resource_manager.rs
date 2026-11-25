use crate::error::{AiError, AiResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use tokio::sync::{watch, RwLock};
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceSnapshot {
    pub total_system_ram_mb: usize,
    pub available_ram_mb: usize,
    pub memory_ceiling_mb: usize,
    pub estimated_model_ram_mb: usize,
    pub cpu_cores: usize,
    pub active_inference_threads: usize,
    pub idle_seconds: u64,
    pub is_model_loaded: bool,
}

pub struct ResourceManager {
    memory_ceiling_mb: AtomicUsize,
    max_cpu_threads: AtomicUsize,
    last_activity: RwLock<Instant>,
    loaded_model_ram_mb: AtomicUsize,
    loaded_stt_ram_mb: AtomicUsize,
    stt_last_activity: RwLock<Instant>,
    cancellation_registry: RwLock<HashMap<String, watch::Sender<bool>>>,
}

impl ResourceManager {
    pub fn new(memory_ceiling_mb: usize, max_threads: usize) -> Self {
        let cpu_count = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);

        // Clamp threads so at least 1 core is preserved for OS / UI responsivity
        let clamped_threads = if max_threads == 0 {
            (cpu_count.saturating_sub(1)).max(1)
        } else {
            max_threads.min((cpu_count.saturating_sub(1)).max(1))
        };

        let now = Instant::now();
        Self {
            memory_ceiling_mb: AtomicUsize::new(memory_ceiling_mb.max(512)),
            max_cpu_threads: AtomicUsize::new(clamped_threads),
            last_activity: RwLock::new(now),
            loaded_model_ram_mb: AtomicUsize::new(0),
            loaded_stt_ram_mb: AtomicUsize::new(0),
            stt_last_activity: RwLock::new(now),
            cancellation_registry: RwLock::new(HashMap::new()),
        }
    }

    pub fn set_memory_ceiling(&self, mb: usize) {
        self.memory_ceiling_mb.store(mb.max(512), Ordering::SeqCst);
    }

    pub fn get_memory_ceiling(&self) -> usize {
        self.memory_ceiling_mb.load(Ordering::SeqCst)
    }

    pub fn get_recommended_threads(&self) -> usize {
        self.max_cpu_threads.load(Ordering::SeqCst)
    }

    pub async fn touch_activity(&self) {
        let mut act = self.last_activity.write().await;
        *act = Instant::now();
    }

    pub async fn idle_seconds(&self) -> u64 {
        let act = self.last_activity.read().await;
        act.elapsed().as_secs()
    }

    pub async fn should_auto_unload(&self, timeout_minutes: usize) -> bool {
        if self.loaded_model_ram_mb.load(Ordering::SeqCst) == 0 {
            return false;
        }
        let idle_secs = self.idle_seconds().await;
        let timeout_secs = (timeout_minutes as u64) * 60;
        idle_secs >= timeout_secs
    }

    pub fn record_model_loaded(&self, ram_mb: usize) {
        self.loaded_model_ram_mb.store(ram_mb, Ordering::SeqCst);
    }

    pub fn record_model_unloaded(&self) {
        self.loaded_model_ram_mb.store(0, Ordering::SeqCst);
    }

    pub fn record_stt_loaded(&self, ram_mb: usize) {
        self.loaded_stt_ram_mb.store(ram_mb, Ordering::SeqCst);
    }

    pub fn record_stt_unloaded(&self) {
        self.loaded_stt_ram_mb.store(0, Ordering::SeqCst);
    }

    pub fn get_loaded_llm_ram_mb(&self) -> usize {
        self.loaded_model_ram_mb.load(Ordering::SeqCst)
    }

    pub fn get_loaded_stt_ram_mb(&self) -> usize {
        self.loaded_stt_ram_mb.load(Ordering::SeqCst)
    }

    pub fn get_total_allocated_ram_mb(&self) -> usize {
        self.loaded_model_ram_mb.load(Ordering::SeqCst)
            + self.loaded_stt_ram_mb.load(Ordering::SeqCst)
    }

    pub async fn touch_stt_activity(&self) {
        let mut act = self.stt_last_activity.write().await;
        *act = Instant::now();
    }

    pub async fn stt_idle_seconds(&self) -> u64 {
        let act = self.stt_last_activity.read().await;
        act.elapsed().as_secs()
    }

    pub async fn should_auto_unload_stt(&self, timeout_minutes: usize) -> bool {
        if self.loaded_stt_ram_mb.load(Ordering::SeqCst) == 0 {
            return false;
        }
        let idle_secs = self.stt_idle_seconds().await;
        let timeout_secs = (timeout_minutes as u64) * 60;
        idle_secs >= timeout_secs
    }

    /// Returns clamped thread count tailored for CPU STT inference without saturating OS Core 0.
    pub fn get_stt_threads(&self) -> usize {
        self.max_cpu_threads.load(Ordering::SeqCst).clamp(1, 3)
    }

    /// Queries Windows system memory using GlobalMemoryStatusEx.
    /// Returns available physical RAM in megabytes.
    pub fn probe_available_ram_mb() -> usize {
        #[cfg(target_os = "windows")]
        {
            use std::mem::size_of;
            use windows_sys::Win32::System::SystemInformation::{
                GlobalMemoryStatusEx, MEMORYSTATUSEX,
            };

            unsafe {
                let mut mem: MEMORYSTATUSEX = std::mem::zeroed();
                mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
                if GlobalMemoryStatusEx(&mut mem) != 0 {
                    return (mem.ullAvailPhys / (1024 * 1024)) as usize;
                }
            }
        }
        // Conservative fallback for non-Windows platforms or probe failures
        4000
    }

    /// Validates LLM model loading against both:
    /// 1. Configured admission ceiling (accounting for any currently loaded STT model).
    /// 2. Actual physical available RAM (with mandatory 1,500 MB Windows OS safety buffer).
    pub fn validate_model_loading_headroom(
        &self,
        estimated_model_ram_mb: usize,
        available_ram_mb: usize,
    ) -> AiResult<()> {
        let ceiling = self.memory_ceiling_mb.load(Ordering::SeqCst);
        let stt_ram = self.loaded_stt_ram_mb.load(Ordering::SeqCst);
        let combined_ram = estimated_model_ram_mb + stt_ram;

        if combined_ram > ceiling {
            return Err(AiError::ResourceConstraint(format!(
                "Model requires estimated {} MB RAM (combined {} MB with active STT {} MB), \
                which exceeds the configured admission ceiling of {} MB. \
                Please increase the ceiling in settings or choose a more compact model.",
                estimated_model_ram_mb, combined_ram, stt_ram, ceiling
            )));
        }

        // Mandatory safety buffer of 1,500 MB reserved for Windows 11, DWM, and desktop responsiveness
        let safety_buffer_mb = 1500;
        if available_ram_mb < estimated_model_ram_mb + safety_buffer_mb {
            return Err(AiError::ResourceConstraint(format!(
                "Insufficient system RAM: Model requires estimated {} MB, but only {} MB available. \
                A minimum system buffer of {} MB is required for Windows stability.",
                estimated_model_ram_mb, available_ram_mb, safety_buffer_mb
            )));
        }

        Ok(())
    }

    /// Convenience pre-admission gate combining live OS telemetry probe and policy validation.
    pub fn validate_admission(&self, estimated_model_ram_mb: usize) -> AiResult<()> {
        let available_ram_mb = Self::probe_available_ram_mb();
        self.validate_model_loading_headroom(estimated_model_ram_mb, available_ram_mb)
    }

    /// Validates STT model loading against both:
    /// 1. Configured admission ceiling (accounting for any currently loaded LLM model).
    /// 2. Actual physical available RAM (with mandatory 1,500 MB Windows OS safety buffer).
    pub fn validate_stt_headroom(
        &self,
        estimated_stt_ram_mb: usize,
        available_ram_mb: usize,
    ) -> AiResult<()> {
        let ceiling = self.memory_ceiling_mb.load(Ordering::SeqCst);
        let llm_ram = self.loaded_model_ram_mb.load(Ordering::SeqCst);
        let combined_ram = llm_ram + estimated_stt_ram_mb;

        if combined_ram > ceiling {
            return Err(AiError::ResourceConstraint(format!(
                "STT model requires estimated {} MB RAM (combined {} MB with active LLM {} MB), \
                exceeding configured pool ceiling of {} MB. Unload LLM, raise the ceiling in Settings, \
                or choose a lighter STT model.",
                estimated_stt_ram_mb, combined_ram, llm_ram, ceiling
            )));
        }

        let safety_buffer_mb = 1500;
        if available_ram_mb < estimated_stt_ram_mb + safety_buffer_mb {
            return Err(AiError::ResourceConstraint(format!(
                "Insufficient system RAM for STT model: requires {} MB plus {} MB OS safety buffer, \
                but only {} MB available.",
                estimated_stt_ram_mb, safety_buffer_mb, available_ram_mb
            )));
        }

        Ok(())
    }

    /// Live OS admission check for STT model loading.
    pub fn validate_stt_admission(&self, estimated_stt_ram_mb: usize) -> AiResult<()> {
        let available_ram_mb = Self::probe_available_ram_mb();
        self.validate_stt_headroom(estimated_stt_ram_mb, available_ram_mb)
    }

    /// Validates lightweight offline TTS synthesis and PCM buffering headroom against
    /// the configured memory ceiling and Windows OS stability buffer.
    pub fn validate_tts_headroom(
        &self,
        estimated_tts_ram_mb: usize,
        available_ram_mb: usize,
    ) -> AiResult<()> {
        if estimated_tts_ram_mb > 256 {
            return Err(AiError::ResourceConstraint(format!(
                "TTS memory request of {} MB exceeds the 256 MB buffer safety limit.",
                estimated_tts_ram_mb
            )));
        }

        let ceiling = self.memory_ceiling_mb.load(Ordering::SeqCst);
        let allocated_ram = self.get_total_allocated_ram_mb();
        let combined_ram = allocated_ram + estimated_tts_ram_mb;

        if combined_ram > ceiling {
            return Err(AiError::ResourceConstraint(format!(
                "Offline TTS requires ~{} MB RAM (combined {} MB with active AI allocations {} MB), \
                exceeding configured pool ceiling of {} MB.",
                estimated_tts_ram_mb, combined_ram, allocated_ram, ceiling
            )));
        }

        // Preserve at least 512 MB free physical RAM so Windows audio mixing and DWM stay responsive.
        let safety_buffer_mb = 512;
        if available_ram_mb < estimated_tts_ram_mb + safety_buffer_mb {
            return Err(AiError::ResourceConstraint(format!(
                "Insufficient system RAM for offline TTS: requires {} MB plus {} MB OS safety buffer, \
                but only {} MB available.",
                estimated_tts_ram_mb, safety_buffer_mb, available_ram_mb
            )));
        }

        Ok(())
    }

    /// Live OS admission check for offline TTS synthesis/playback.
    pub fn validate_tts_admission(&self, estimated_tts_ram_mb: usize) -> AiResult<()> {
        let available_ram_mb = Self::probe_available_ram_mb();
        self.validate_tts_headroom(estimated_tts_ram_mb, available_ram_mb)
    }

    pub async fn create_cancellation_handle(&self, request_id: &str) -> watch::Receiver<bool> {
        let (tx, rx) = watch::channel(false);
        let mut reg = self.cancellation_registry.write().await;
        reg.insert(request_id.to_string(), tx);
        rx
    }

    pub async fn cancel_request(&self, request_id: &str) -> bool {
        let mut reg = self.cancellation_registry.write().await;
        if let Some(tx) = reg.remove(request_id) {
            let _ = tx.send(true);
            info!("Inference request '{}' cancelled by user", request_id);
            true
        } else {
            warn!("No active request found with id '{}' to cancel", request_id);
            false
        }
    }

    pub async fn cleanup_request(&self, request_id: &str) {
        let mut reg = self.cancellation_registry.write().await;
        reg.remove(request_id);
    }
}

impl Default for ResourceManager {
    fn default() -> Self {
        Self::new(2048, 3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_tts_headroom_enforces_limits() {
        let rm = ResourceManager::new(1024, 3);
        // Nominal case
        assert!(rm.validate_tts_headroom(32, 2000).is_ok());

        // Reject unbounded PCM synthesis requests > 256 MB
        assert!(matches!(
            rm.validate_tts_headroom(300, 4096),
            Err(AiError::ResourceConstraint(_))
        ));

        // Enforce 512 MB physical RAM OS safety buffer
        assert!(matches!(
            rm.validate_tts_headroom(32, 400),
            Err(AiError::ResourceConstraint(_))
        ));

        // Enforce combined pool ceiling alongside active LLM + STT
        rm.record_model_loaded(800);
        rm.record_stt_loaded(200);
        assert!(matches!(
            rm.validate_tts_headroom(32, 4096),
            Err(AiError::ResourceConstraint(_))
        ));
    }
}
