use crate::error::CoreResult;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static PROCESS_START: OnceLock<Instant> = OnceLock::new();

#[cfg(target_os = "windows")]
static CPU_PREV_TIMES: OnceLock<Mutex<Option<(u64, u64)>>> = OnceLock::new();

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

        let usage_pct = Self::sample_cpu_usage_pct();

        CpuTelemetry {
            usage_pct,
            core_count: (logical_processors / 2).max(1),
            logical_processors,
        }
    }

    #[cfg(target_os = "windows")]
    fn sample_cpu_usage_pct() -> f32 {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::GetSystemTimes;

        fn ft_to_u64(ft: FILETIME) -> u64 {
            ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
        }

        let mut idle = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut kernel = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut user = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };

        let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
        if ok == 0 {
            return 0.0;
        }

        let idle_ticks = ft_to_u64(idle);
        let total_ticks = ft_to_u64(kernel).saturating_add(ft_to_u64(user));

        let cell = CPU_PREV_TIMES.get_or_init(|| Mutex::new(None));
        let mut prev_guard = match cell.lock() {
            Ok(g) => g,
            Err(_) => return 0.0,
        };

        if let Some((prev_idle, prev_total)) = *prev_guard {
            let delta_total = total_ticks.saturating_sub(prev_total);
            let delta_idle = idle_ticks.saturating_sub(prev_idle);
            *prev_guard = Some((idle_ticks, total_ticks));
            if delta_total == 0 {
                return 0.0;
            }
            let busy = delta_total.saturating_sub(delta_idle);
            ((busy as f64 / delta_total as f64) * 100.0).clamp(0.0, 100.0) as f32
        } else {
            // Take a short initial delta sample once so even the first snapshot shows real CPU load
            drop(prev_guard);
            std::thread::sleep(std::time::Duration::from_millis(35));
            let mut idle2 = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            let mut kernel2 = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            let mut user2 = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            if unsafe { GetSystemTimes(&mut idle2, &mut kernel2, &mut user2) } != 0 {
                let idle_2 = ft_to_u64(idle2);
                let total_2 = ft_to_u64(kernel2).saturating_add(ft_to_u64(user2));
                if let Ok(mut guard) = cell.lock() {
                    *guard = Some((idle_2, total_2));
                }
                let dt = total_2.saturating_sub(total_ticks);
                let di = idle_2.saturating_sub(idle_ticks);
                if dt > 0 {
                    let busy = dt.saturating_sub(di);
                    return ((busy as f64 / dt as f64) * 100.0).clamp(0.0, 100.0) as f32;
                }
            }
            0.0
        }
    }

    #[cfg(not(target_os = "windows"))]
    fn sample_cpu_usage_pct() -> f32 {
        0.0
    }

    pub fn snapshot(active_modules_count: usize, local_ai_ready: bool) -> CoreResult<SystemHealth> {
        let memory = Self::probe_memory()?;
        let cpu = Self::probe_cpu();
        let uptime_seconds = PROCESS_START.get_or_init(Instant::now).elapsed().as_secs();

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
            uptime_seconds,
            active_modules_count,
            local_ai_ready,
            timestamp_utc: now_utc,
        })
    }
}
