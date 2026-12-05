//! Ports owned by the application layer. Infrastructure implements them and the
//! composition root injects the implementations, so services depend only on
//! these abstractions, never on filesystem layouts or tool-specific formats.
use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use crate::{
    domain::{
        Catalog, ExecutionOutcome, Game, LaunchStatus, PreparedExecution, PreviewImage,
        PreviewProgress, PreviewScene, PreviewSceneInfo, PreviewStatus, PreviewToolInfo, Shader,
        ShaderId,
    },
    error::AppError,
};

/// Loads and atomically saves the whole catalog.
pub trait CatalogRepository: Send + Sync {
    fn load(&self) -> Result<Catalog, AppError>;
    fn save(&self, catalog: &Catalog) -> Result<(), AppError>;
}

/// Copies imported shader sources into Basalto's managed library.
pub trait ShaderLibrary: Send + Sync {
    /// Copies `source` into the library as the source of shader `id` and
    /// returns the path of the copy.
    fn import_source(&self, id: ShaderId, source: &Path) -> Result<PathBuf, String>;
    /// Removes the copy at `path`, when it is the library's own copy for
    /// shader `id`. Any other path is refused with `Err` and left untouched.
    fn discard_source(&self, id: ShaderId, path: &Path) -> Result<(), String>;
}

/// Writes generated files and launches a prepared execution.
pub trait ExecutionEngine: Send + Sync {
    fn execute(&self, execution: &PreparedExecution) -> Result<ExecutionOutcome, String>;
    /// Writes the generated files and copies only, without starting a process.
    fn publish_files(&self, execution: &PreparedExecution) -> Result<(), String>;
    /// Whether a process this engine started is still running or how it ended.
    fn launch_status(&self, _process_id: u32) -> LaunchStatus {
        LaunchStatus::Unknown
    }
}

/// Included starter effects: their registrations and their packaged bytes.
pub trait StarterLibrary: Send + Sync {
    /// Expected registrations, without writes. Used to detect catalog conflicts first.
    fn shaders(&self) -> Vec<Shader>;
    /// True when `shader` exactly matches an earlier revision's registration of
    /// an included effect, so it can move to the current one.
    fn is_earlier_registration(&self, shader: &Shader) -> bool;
    /// Materialize or verify exact packaged bytes. Never replace an existing file.
    fn materialize(&self) -> Result<(), String>;
}

/// Isolated native preview scenes, sessions and evidence.
pub trait PreviewRuntime: Send + Sync {
    fn tool_info(&self) -> Option<PreviewToolInfo> {
        None
    }
    fn scenes(&self) -> Vec<PreviewSceneInfo>;
    /// What a captured preview needs and this system lacks; empty when it can run.
    fn missing(&self) -> Vec<String>;
    /// The same for a preview shown in a native window.
    fn window_missing(&self) -> Vec<String>;
    fn run_window(
        &self,
        plan: &PreparedExecution,
        root: &Path,
        title: &str,
        cancel: &AtomicBool,
        progress: &dyn Fn(PreviewProgress),
    ) -> Result<String, String>;
    fn session_directory(&self, id: uuid::Uuid) -> PathBuf;
    fn create_session(&self, id: uuid::Uuid) -> Result<PathBuf, String>;
    fn game(&self, scene: PreviewScene, id: uuid::Uuid, root: &Path) -> Result<Game, String>;
    fn run(
        &self,
        plan: &PreparedExecution,
        root: &Path,
        cancel: &AtomicBool,
        progress: &dyn Fn(PreviewProgress),
    ) -> Result<String, String>;
    fn image(&self, id: uuid::Uuid, image: PreviewImage) -> Result<String, String>;
    fn diagnostics(&self, id: uuid::Uuid) -> String;
    /// Keeps the final status of a session with its evidence. A session whose
    /// directory was never created (the run failed before that) has no
    /// evidence, and nothing is written for it. An existing record is never
    /// replaced.
    fn record_result(&self, status: &PreviewStatus) -> Result<(), String>;
}
