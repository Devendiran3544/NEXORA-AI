use crate::error::{AssistantError, AssistantResult};
use crate::intent::VolumeOperation;
use nexora_core::HardwareWatchdog;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppCatalogEntry {
    pub id: String,
    pub display_name: String,
    pub aliases: Vec<String>,
    pub target: String,
    pub is_uri: bool,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolumeState {
    pub percent: u8,
    pub muted: bool,
    pub supported: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsSystemOverview {
    pub os_name: String,
    pub hostname: String,
    pub cpu_usage_pct: f32,
    pub logical_processors: usize,
    pub ram_total_mb: u64,
    pub ram_used_mb: u64,
    pub ram_free_mb: u64,
    pub ram_pressure_pct: f32,
    pub uptime_seconds: u64,
    pub system_drive_free_gb: f64,
    pub system_drive_total_gb: f64,
    pub volume_percent: Option<u8>,
    pub volume_muted: Option<bool>,
}

/// Curated safe Windows application allowlist. Strictly avoids shells (`cmd`, `powershell`, etc.)
/// or arbitrary unvalidated binary execution.
pub fn curated_app_catalog() -> Vec<AppCatalogEntry> {
    let sys32 = PathBuf::from(r"C:\Windows\System32");
    let win_dir = PathBuf::from(r"C:\Windows");
    let local_app_data = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(r"C:\Users\Public"));

    let candidates: Vec<(&str, &str, &[&str], PathBuf, bool)> = vec![
        (
            "notepad",
            "Notepad",
            &["notepad", "text editor"],
            sys32.join("notepad.exe"),
            false,
        ),
        (
            "calculator",
            "Calculator",
            &["calc", "calculator"],
            sys32.join("calc.exe"),
            false,
        ),
        (
            "mspaint",
            "Paint",
            &["paint", "mspaint"],
            sys32.join("mspaint.exe"),
            false,
        ),
        (
            "explorer",
            "File Explorer",
            &["explorer", "file explorer", "files"],
            win_dir.join("explorer.exe"),
            false,
        ),
        (
            "taskmgr",
            "Task Manager",
            &["task manager", "taskmgr"],
            sys32.join("Taskmgr.exe"),
            false,
        ),
        (
            "control",
            "Control Panel",
            &["control panel", "control"],
            sys32.join("control.exe"),
            false,
        ),
        (
            "snipping_tool",
            "Snipping Tool",
            &["snipping tool", "screenshot"],
            sys32.join("SnippingTool.exe"),
            false,
        ),
        (
            "settings",
            "Windows Settings",
            &["settings", "windows settings"],
            PathBuf::from("ms-settings:"),
            true,
        ),
        (
            "vscode",
            "Visual Studio Code",
            &["vscode", "vs code", "visual studio code", "code"],
            local_app_data.join(r"Programs\Microsoft VS Code\Code.exe"),
            false,
        ),
        (
            "edge",
            "Microsoft Edge",
            &["edge", "microsoft edge", "browser"],
            PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
            false,
        ),
        (
            "chrome",
            "Google Chrome",
            &["chrome", "google chrome"],
            PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            false,
        ),
    ];

    candidates
        .into_iter()
        .map(|(id, name, aliases, path, is_uri)| {
            let available = is_uri || path.exists();
            AppCatalogEntry {
                id: id.to_string(),
                display_name: name.to_string(),
                aliases: aliases.iter().map(|s| s.to_string()).collect(),
                target: path.to_string_lossy().to_string(),
                is_uri,
                available,
            }
        })
        .collect()
}

pub fn resolve_curated_app(query: &str) -> AssistantResult<AppCatalogEntry> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Err(AssistantError::Validation(
            "Application name cannot be empty.".to_string(),
        ));
    }

    // Explicitly block raw shell interpreters
    if matches!(
        q.as_str(),
        "cmd"
            | "cmd.exe"
            | "powershell"
            | "powershell.exe"
            | "pwsh"
            | "pwsh.exe"
            | "bash"
            | "wscript"
    ) {
        return Err(AssistantError::SecurityViolation(
            "Unrestricted shell execution is disabled by NEXORA security policy.".to_string(),
        ));
    }

    let catalog = curated_app_catalog();
    let matched = catalog.into_iter().find(|entry| {
        entry.id.eq_ignore_ascii_case(&q)
            || entry.display_name.eq_ignore_ascii_case(&q)
            || entry.aliases.iter().any(|a| a.eq_ignore_ascii_case(&q))
    });

    match matched {
        Some(entry) if entry.available => Ok(entry),
        Some(entry) => Err(AssistantError::NotFound(format!(
            "{} is not installed at '{}'",
            entry.display_name, entry.target
        ))),
        None => Err(AssistantError::SecurityViolation(format!(
            "Application '{}' is not in NEXORA's approved application catalog.",
            query.trim()
        ))),
    }
}

#[cfg(target_os = "windows")]
pub fn launch_resolved_app(entry: &AppCatalogEntry) -> AssistantResult<()> {
    if entry.is_uri {
        return shell_open_target(&entry.target);
    }
    std::process::Command::new(&entry.target)
        .spawn()
        .map(|_| ())
        .map_err(|e| {
            AssistantError::WindowsError(format!("Failed to launch {}: {}", entry.display_name, e))
        })
}

#[cfg(not(target_os = "windows"))]
pub fn launch_resolved_app(_entry: &AppCatalogEntry) -> AssistantResult<()> {
    Err(AssistantError::WindowsError(
        "Windows application launcher requires Windows host".to_string(),
    ))
}

#[cfg(target_os = "windows")]
pub fn open_verified_local_path(canon_path: &Path) -> AssistantResult<()> {
    let path_str = canon_path
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_string();
    shell_open_target(&path_str)
}

#[cfg(not(target_os = "windows"))]
pub fn open_verified_local_path(_canon_path: &Path) -> AssistantResult<()> {
    Err(AssistantError::WindowsError(
        "Path opening requires Windows host".to_string(),
    ))
}

#[cfg(target_os = "windows")]
fn shell_open_target(target: &str) -> AssistantResult<()> {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = HSTRING::from(target);
    let hinst = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if (hinst.0 as isize) <= 32 {
        return Err(AssistantError::WindowsError(format!(
            "Windows ShellExecuteW failed (code={}) for '{}'",
            hinst.0 as isize, target
        )));
    }
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn lock_windows_workstation() -> AssistantResult<()> {
    use windows::Win32::System::Shutdown::LockWorkStation;
    unsafe {
        LockWorkStation()
            .map_err(|e| AssistantError::WindowsError(format!("LockWorkStation failed: {}", e)))
    }
}

#[cfg(not(target_os = "windows"))]
pub fn lock_windows_workstation() -> AssistantResult<()> {
    Err(AssistantError::WindowsError(
        "LockWorkStation requires Windows host".to_string(),
    ))
}

#[cfg(target_os = "windows")]
pub fn control_master_volume(op: VolumeOperation) -> AssistantResult<VolumeState> {
    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    let handle = std::thread::Builder::new()
        .name("nexora-win-volume".to_string())
        .spawn(move || -> AssistantResult<VolumeState> {
            unsafe {
                let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
                let should_uninit = hr.is_ok();
                if hr.is_err() && hr != RPC_E_CHANGED_MODE {
                    return Err(AssistantError::WindowsError(format!(
                        "COM init failed for Windows volume control: {:?}",
                        hr
                    )));
                }

                let res = (|| -> AssistantResult<VolumeState> {
                    let enumerator: IMMDeviceEnumerator =
                        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| {
                            AssistantError::WindowsError(format!(
                                "IMMDeviceEnumerator creation failed: {}",
                                e
                            ))
                        })?;
                    let device = enumerator
                        .GetDefaultAudioEndpoint(eRender, eConsole)
                        .map_err(|e| {
                            AssistantError::WindowsError(format!(
                                "No active audio output endpoint found: {}",
                                e
                            ))
                        })?;
                    let endpoint: IAudioEndpointVolume =
                        device.Activate(CLSCTX_ALL, None).map_err(|e| {
                            AssistantError::WindowsError(format!(
                                "Failed activating IAudioEndpointVolume: {}",
                                e
                            ))
                        })?;

                    match op {
                        VolumeOperation::Get => {}
                        VolumeOperation::Set { percent } => {
                            let scalar = (percent.min(100) as f32) / 100.0;
                            endpoint
                                .SetMasterVolumeLevelScalar(scalar, std::ptr::null())
                                .map_err(|e| {
                                    AssistantError::WindowsError(format!(
                                        "SetMasterVolumeLevelScalar failed: {}",
                                        e
                                    ))
                                })?;
                        }
                        VolumeOperation::Step { delta } => {
                            let cur = endpoint.GetMasterVolumeLevelScalar().unwrap_or(0.5);
                            let next = (cur + (delta as f32 / 100.0)).clamp(0.0, 1.0);
                            endpoint
                                .SetMasterVolumeLevelScalar(next, std::ptr::null())
                                .map_err(|e| {
                                    AssistantError::WindowsError(format!(
                                        "SetMasterVolumeLevelScalar failed: {}",
                                        e
                                    ))
                                })?;
                        }
                        VolumeOperation::Mute { muted } => {
                            endpoint.SetMute(muted, std::ptr::null()).map_err(|e| {
                                AssistantError::WindowsError(format!("SetMute failed: {}", e))
                            })?;
                        }
                    }

                    let scalar = endpoint.GetMasterVolumeLevelScalar().unwrap_or(0.0);
                    let muted = endpoint.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                    Ok(VolumeState {
                        percent: (scalar * 100.0).round().clamp(0.0, 100.0) as u8,
                        muted,
                        supported: true,
                    })
                })();

                if should_uninit {
                    CoUninitialize();
                }
                res
            }
        })
        .map_err(|e| AssistantError::WindowsError(format!("Volume thread failed: {}", e)))?;

    handle.join().map_err(|_| {
        AssistantError::WindowsError("Windows volume worker thread panicked".to_string())
    })?
}

#[cfg(not(target_os = "windows"))]
pub fn control_master_volume(_op: VolumeOperation) -> AssistantResult<VolumeState> {
    Ok(VolumeState {
        percent: 50,
        muted: false,
        supported: false,
    })
}

#[cfg(target_os = "windows")]
fn probe_system_drive_gb() -> (f64, f64) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let root: Vec<u16> = OsStr::new("C:\\")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut avail_to_caller = 0u64;
    let mut total_bytes = 0u64;
    let mut total_free = 0u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            root.as_ptr(),
            &mut avail_to_caller,
            &mut total_bytes,
            &mut total_free,
        )
    };
    if ok != 0 {
        let gb = 1024.0 * 1024.0 * 1024.0;
        (
            ((avail_to_caller as f64 / gb) * 10.0).round() / 10.0,
            ((total_bytes as f64 / gb) * 10.0).round() / 10.0,
        )
    } else {
        (0.0, 0.0)
    }
}

#[cfg(not(target_os = "windows"))]
fn probe_system_drive_gb() -> (f64, f64) {
    (50.0, 256.0)
}

pub fn collect_windows_system_overview(
    active_modules_count: usize,
    local_ai_ready: bool,
) -> AssistantResult<WindowsSystemOverview> {
    let health = HardwareWatchdog::snapshot(active_modules_count, local_ai_ready)?;
    let (free_gb, total_gb) = probe_system_drive_gb();
    let vol = control_master_volume(VolumeOperation::Get).ok();
    let hostname = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "NEXORA-WIN11".to_string());

    Ok(WindowsSystemOverview {
        os_name: format!("Windows ({})", std::env::consts::ARCH),
        hostname,
        cpu_usage_pct: health.cpu.usage_pct,
        logical_processors: health.cpu.logical_processors,
        ram_total_mb: health.memory.total_mb,
        ram_used_mb: health.memory.used_mb,
        ram_free_mb: health.memory.free_mb,
        ram_pressure_pct: health.memory.pressure_pct,
        uptime_seconds: health.uptime_seconds,
        system_drive_free_gb: free_gb,
        system_drive_total_gb: total_gb,
        volume_percent: vol.as_ref().filter(|v| v.supported).map(|v| v.percent),
        volume_muted: vol.as_ref().filter(|v| v.supported).map(|v| v.muted),
    })
}
