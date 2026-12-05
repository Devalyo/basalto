mod gamescope;
mod support;
mod vkbasalt;

pub use gamescope::GamescopeBackend;
pub use vkbasalt::VkBasaltBackend;

use crate::domain::{BackendId, PostProcessingBackend};

pub fn built_in_backends() -> Vec<Box<dyn PostProcessingBackend>> {
    vec![Box::new(VkBasaltBackend), Box::new(GamescopeBackend)]
}

/// The backend the native preview bench is qualified against. Its scenes are
/// native Vulkan programs, which the vkBasalt adapter applies to directly.
/// Chosen here, beside the built-in list, so application services stay
/// independent of concrete backends.
pub fn native_preview_backend() -> BackendId {
    VkBasaltBackend.id()
}
