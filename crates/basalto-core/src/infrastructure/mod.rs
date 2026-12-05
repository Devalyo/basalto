mod bundled_vkmark;
mod execution;
pub(crate) mod fs_guard;
mod json_catalog_repository;
mod loader_probe;
mod managed_vkbasalt;
mod preview_runtime;
mod preview_scene;
mod preview_window;
mod process_guard;
mod shader_library;
mod starter_library;
mod system_context;

pub use execution::*;
pub use json_catalog_repository::*;
pub use managed_vkbasalt::{
    active_managed_vkbasalt, LinuxDependencyProbe, ManagedVkBasaltStore, RuntimeDependencyProbe,
};
pub use preview_runtime::NativePreviewRuntime;
pub use shader_library::*;
pub use starter_library::*;
pub use system_context::*;

/// The bundled native payloads (managed vkBasalt and the preview tools) are
/// x86-64 glibc ELF binaries; this is the single check for whether they run here.
pub(crate) fn bundled_payloads_supported() -> bool {
    cfg!(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_env = "gnu"
    ))
}
