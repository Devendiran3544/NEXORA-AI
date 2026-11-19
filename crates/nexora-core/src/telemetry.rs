use crate::error::CoreResult;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MemoryTelemetry {
    pub total_mb: u64,
    pub used_mb: u64,
    pub free_mb: u64,
    pub pressure_pct: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CpuTelemetry {
    pub usage_pct: f32,
    pub core_count: usize,
    pub logical_processors: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SystemHealth {
    pub status: String, // "healthy", "degraded", "critical"
    pub cpu: CpuTelemetry,
    pub memory: MemoryTelemetry,
    pub uptime_seconds: u64,
    pub active_modules_count: usize,
    pub local_ai_ready: bool,
    pub timestamp_utc: String,
}

pub struct HardwareWatchdog;

impl HardwareWatchdog {
    #[cfg(target_os = "windows")]
    pub fn probe_memory() -> CoreResult<MemoryTelemetry> {
        use std::mem::size_of;
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

        unsafe {
            let mut mem: MEMORYSTATUSEX = std::mem::zeroed();
            mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;

            if GlobalMemoryStatusEx(&mut mem) != 0 {
                let total_bytes = mem.ullTotalPhys;
                let free_bytes = mem.ullAvailPhys;
                let used_bytes = total_bytes.saturating_sub(free_bytes);

                let total_mb = total_bytes / (1024 * 1024);
                let free_mb = free_bytes / (1024 * 1024);
                let used_mb = used_bytes / (1024 * 1024);
                let pressure_pct = mem.dwMemoryLoad as f32;

                Ok(MemoryTelemetry {
                    total_mb,
                    used_mb,
                    free_mb,
                    pressure_pct,
                })
            } else {
                Err(crate::error::CoreError::TelemetryError(
                    "GlobalMemoryStatusEx call failed".to_string(),
                ))
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    pub fn probe_memory() -> CoreResult<MemoryTelemetry> {
        Ok(MemoryTelemetry {
            total_mb: 12288,
            used_mb: 4096,
            free_mb: 8192,
            pressure_pct: 33.3,
        })
    }

    pub fn probe_cpu() -> CpuTelemetry {
        let logical_processors = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);

        CpuTelemetry {
            usage_pct: 0.0, // Initialized baseline
            core_count: (logical_processors / 2).max(1),
            logical_processors,
        }
    }

    pub fn snapshot(active_modules_count: usize, local_ai_ready: bool) -> CoreResult<SystemHealth> {
        let memory = Self::probe_memory()?;
        let cpu = Self::probe_cpu();

        let status = if memory.pressure_pct > 92.0 {
            "critical".to_string()
        } else if memory.pressure_pct > 80.0 {
            "degraded".to_string()
        } else {
            "healthy".to_string()
        };

        let now_utc = chrono::Utc::now().to_rfc3339();

        Ok(SystemHealth {
            status,
            cpu,
            memory,
            uptime_seconds: 0,
            active_modules_count,
            local_ai_ready,
            timestamp_utc: now_utc,
        })
    }
}
