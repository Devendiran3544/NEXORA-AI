pub mod cloud;
pub mod context;
pub mod error;
pub mod local;
pub mod model_manager;
pub mod orchestrator;
pub mod provider;
pub mod resource_manager;
pub mod router;
pub mod sidecar;

pub use cloud::{AnthropicProvider, GeminiProvider, OpenAiProvider};
pub use context::{ContextManager, ExportFormat, TokenEstimator};
pub use error::{AiError, AiResult};
pub use local::LocalSidecarProvider;
pub use model_manager::{
    DownloadProgress, DownloadStatus, ModelManager, ModelMetadata, StorageUsageReport,
};
pub use orchestrator::AiOrchestrator;
pub use provider::{
    ChatMessage, CompletionRequest, CompletionResponse, LlmProvider, ProviderHealth, StreamChunk,
    TokenUsage,
};
pub use resource_manager::{ResourceManager, ResourceSnapshot};
pub use router::{
    AiRouter, RoutingContext, RoutingDecision, RoutingMode, TaskClassifier, TaskComplexity,
};
pub use sidecar::SidecarProcessManager;
