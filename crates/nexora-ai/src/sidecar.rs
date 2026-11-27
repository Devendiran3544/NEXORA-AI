use crate::error::{AiError, AiResult};
use crate::local::LocalSidecarProvider;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tracing::{info, warn};

pub struct SidecarProcessManager {
    child_process: Mutex<Option<Child>>,
    port: u16,
    auth_token: String,
    is_running: Arc<AtomicBool>,
    provider: Arc<LocalSidecarProvider>,
}

impl SidecarProcessManager {
    pub fn new(port: u16, provider: Arc<LocalSidecarProvider>) -> Self {
        // Generate secure 32-character authorization token
        let auth_token = format!("nexora-sec-{}", uuid::Uuid::new_v4().simple());
        Self {
            child_process: Mutex::new(None),
            port,
            auth_token,
            is_running: Arc::new(AtomicBool::new(false)),
            provider,
        }
    }

    pub fn auth_token(&self) -> &str {
        &self.auth_token
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn is_running(&self) -> bool {
        self.is_running.load(Ordering::SeqCst)
    }

    fn find_python() -> PathBuf {
        let candidate =
            PathBuf::from(r"C:\Users\mdev5\AppData\Local\Programs\Python\Python312\python.exe");
        if candidate.exists() {
            return candidate;
        }
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            for rel in [
                r"Programs\Python\Python312\python.exe",
                r"Programs\Python\Python311\python.exe",
                r"Programs\Python\Python313\python.exe",
            ] {
                let p = PathBuf::from(&local_app).join(rel);
                if p.exists() {
                    return p;
                }
            }
        }
        PathBuf::from("python")
    }

    pub fn resolve_script_path() -> Option<PathBuf> {
        if let Ok(explicit) = std::env::var("NEXORA_SIDECAR_SCRIPT") {
            let p = PathBuf::from(explicit);
            if p.exists() {
                return Some(p);
            }
        }

        let relative_candidates = [
            PathBuf::from("services/ai_sidecar/server.py"),
            PathBuf::from("../services/ai_sidecar/server.py"),
            PathBuf::from("../../services/ai_sidecar/server.py"),
            PathBuf::from("../../../services/ai_sidecar/server.py"),
        ];
        for cand in relative_candidates {
            if cand.exists() {
                return Some(cand);
            }
        }

        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(dir) = exe_path.parent() {
                for rel in [
                    "services/ai_sidecar/server.py",
                    "resources/services/ai_sidecar/server.py",
                    "_up_/services/ai_sidecar/server.py",
                ] {
                    let p = dir.join(rel);
                    if p.exists() {
                        return Some(p);
                    }
                }
            }
        }

        None
    }

    pub async fn start(&self) -> AiResult<()> {
        let mut child_guard = self.child_process.lock().await;
        if child_guard.is_some() && self.is_running() {
            info!("Local AI sidecar is already running on port {}", self.port);
            return Ok(());
        }

        let python_bin = Self::find_python();
        let script_path = Self::resolve_script_path().ok_or_else(|| {
            AiError::LocalWorkerOffline(
                "Sidecar script server.py not found in workspace or bundled resources".to_string(),
            )
        })?;
        let canonical_script =
            std::fs::canonicalize(&script_path).unwrap_or_else(|_| script_path.clone());

        info!(
            "Spawning local AI sidecar process {:?} ({:?}) on port {}...",
            canonical_script, python_bin, self.port
        );

        let mut cmd = Command::new(&python_bin);
        if let Some(parent) = canonical_script.parent() {
            cmd.current_dir(parent);
        }
        cmd.arg(&canonical_script)
            .arg("--port")
            .arg(self.port.to_string())
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--token")
            .arg(&self.auth_token);

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let child = cmd.spawn().map_err(|e| {
            AiError::LocalWorkerOffline(format!("Failed to spawn local AI microservice: {}", e))
        })?;

        *child_guard = Some(child);
        self.is_running.store(true, Ordering::SeqCst);

        // Configure the local provider with the generated authorization token
        self.provider.set_auth_token(self.auth_token.clone()).await;

        // Poll health endpoint for up to 5 seconds until worker reports healthy
        let start = std::time::Instant::now();
        let mut ready = false;
        while start.elapsed() < Duration::from_secs(5) {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if self.provider.is_worker_alive().await {
                ready = true;
                break;
            }
        }

        if !ready {
            warn!(
                "Sidecar spawned but not yet responding to health probes on port {}",
                self.port
            );
        } else {
            info!("Local AI sidecar is verified healthy and ready.");
        }

        Ok(())
    }

    pub async fn stop(&self) -> AiResult<()> {
        let mut child_guard = self.child_process.lock().await;
        if let Some(mut child) = child_guard.take() {
            info!(
                "Terminating local AI sidecar process (PID: {})...",
                child.id()
            );
            let _ = child.kill();
            let _ = child.wait();
        }
        self.is_running.store(false, Ordering::SeqCst);
        Ok(())
    }
}

impl Drop for SidecarProcessManager {
    fn drop(&mut self) {
        if let Ok(mut child_guard) = self.child_process.try_lock() {
            if let Some(mut child) = child_guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        self.is_running.store(false, Ordering::SeqCst);
    }
}
