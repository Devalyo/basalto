use serde::Serialize;
use std::path::PathBuf;

/// State of the bundled runtime's files. Serialized as the exact strings the
/// UI has always received: `needsAttention`, `unsupported`, `verified`, `bundled`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ManagedBackendIntegrity {
    /// Selection or installed files are changed, redirected or missing; preserved.
    NeedsAttention,
    /// The bundled payload does not run on this platform.
    Unsupported,
    /// Enabled, and every installed file matches the bundled bytes.
    Verified,
    /// Included but not enabled; enabling has not written anything yet.
    Bundled,
}

/// The state of the build of a backend that Basalto includes. Which backend
/// has one is a fact of its descriptor (`BackendDescriptor::managed_build`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedBackendStatus {
    pub version: String,
    pub revision: String,
    pub platform: String,
    pub payload_sha256: String,
    pub payload_bytes: usize,
    pub destination: PathBuf,
    pub enabled: bool,
    pub can_enable: bool,
    /// A superseded build was selected; enabling switches to this one.
    pub update_available: bool,
    pub integrity: ManagedBackendIntegrity,
    pub message: String,
    pub notices: String,
}
