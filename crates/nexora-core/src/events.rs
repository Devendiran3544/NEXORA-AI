use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CoreEvent {
    ConfigUpdated(String),
    ModuleStatusChanged {
        module_id: String,
        state: String,
    },
    AiInferenceStarted {
        provider_id: String,
        prompt_tokens: usize,
    },
    AiInferenceCompleted {
        provider_id: String,
        completion_tokens: usize,
        latency_ms: u64,
    },
    SecurityAlert {
        severity: String,
        message: String,
    },
    TelemetryUpdated {
        memory_free_mb: u64,
        cpu_pct: f32,
    },
}

#[derive(Clone)]
pub struct EventBus {
    sender: Arc<broadcast::Sender<CoreEvent>>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity);
        Self {
            sender: Arc::new(sender),
        }
    }

    pub fn publish(&self, event: CoreEvent) -> CoreResult<usize> {
        self.sender
            .send(event)
            .map_err(|e| CoreError::EventDispatchError(e.to_string()))
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CoreEvent> {
        self.sender.subscribe()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(256)
    }
}
