pub mod coordinator;
pub mod error;
pub mod intent;
pub mod productivity;
pub mod windows_ops;

pub use coordinator::{AssistantCoordinator, AssistantTurnOutput, PendingConfirmation};
pub use error::{AssistantError, AssistantResult};
pub use intent::{classify_intent, AssistantIntent, SafeSystemOperation, VolumeOperation};
pub use productivity::{
    build_assistant_context_block, read_approved_document, search_approved_files,
    search_local_knowledge, summarize_approved_document, validate_path_in_approved_roots,
    DocumentSummaryResult, FileSearchMatch, KnowledgeSearchResult,
};
pub use windows_ops::{
    collect_windows_system_overview, control_master_volume, curated_app_catalog,
    launch_resolved_app, open_verified_local_path, resolve_curated_app, AppCatalogEntry,
    VolumeState, WindowsSystemOverview,
};
