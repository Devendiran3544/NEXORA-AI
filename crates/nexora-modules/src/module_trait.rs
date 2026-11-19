use crate::context::ModuleContext;
use crate::error::ModuleResult;
use crate::manifest::ModuleManifest;
use async_trait::async_trait;
use std::sync::Arc;

#[async_trait]
pub trait NexoraModule: Send + Sync {
    fn id(&self) -> &str;
    fn manifest(&self) -> &ModuleManifest;

    async fn initialize(&mut self, ctx: Arc<ModuleContext>) -> ModuleResult<()>;
    async fn start(&mut self) -> ModuleResult<()>;
    async fn stop(&mut self) -> ModuleResult<()>;
    async fn teardown(&mut self) -> ModuleResult<()>;
}
