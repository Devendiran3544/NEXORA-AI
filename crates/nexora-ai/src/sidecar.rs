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
        PathBuf::from("python")
    }

    pub async fn start(&self) -> AiResult<()> {
        let mut child_guard = self.child_process.lock().await;
        if child_guard.is_some() && self.is_running() {
            info!("Local AI sidecar is already running on port {}", self.port);
            return Ok(());
        }

        let python_bin = Self::find_python();
        let script_path = PathBuf::from("services/ai_sidecar/server.py");

        if !script_path.exists() {
            return Err(AiError::LocalWorkerOffline(format!(
                "Sidecar script not found at {:?}",
                script_path
            )));
        }

        info!(
            "Spawning local AI sidecar process via {:?} on port {}...",
            python_bin, self.port
        );

        let child = Command::new(&python_bin)
            .arg(&script_path)
            .arg("--port")
            .arg(self.port.to_string())
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--token")
            .arg(&self.auth_token)
            .spawn()
            .map_err(|e| {
                AiError::LocalWorkerOffline(format!("Failed to spawn local AI microservice: {}", e))
            })?;

        *child_guard = Some(child);
        self.is_running.store(true, Ordering::SeqCst);

        // Configure the local provider with the generated authorization token
        self.provider.set_auth_token(self.auth_token.clone()).await;

        // Poll health endpoint for up to 3 seconds until worker reports healthy
        let start = std::time::Instant::now();
        let mut ready = false;
        while start.elapsed() < Duration::from_secs(3) {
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
