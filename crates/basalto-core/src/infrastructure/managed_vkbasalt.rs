//! Offline, explicitly selected runtime. Never registers a global Vulkan layer.
use super::{
    bundled_payloads_supported,
    fs_guard::{
        check_exact_file, ensure_directory_chain, is_plain_absolute, publish, read_regular_bounded,
        to_message, BoundedReadError, DirectoryChainError, ExactFile, Placement,
    },
    loader_probe::{check_libraries, LoaderFault},
};
use crate::domain::{ManagedBackendIntegrity, ManagedBackendStatus, SystemContext};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

pub const REVISION: &str = "0.3.2.10-basalto-6";
pub const PAYLOAD_SHA256: &str = "67c8eeb74155fad43ce48f082d6c4f2bf83626e9383c7f70953e01944d630ba4";
/// Earlier Basalto builds. A selection naming one reads as disabled, so the
/// user switches to the current build by enabling it again.
const SUPERSEDED_REVISIONS: &[&str] = &[
    "0.3.2.10-basalto-no-fxaa-1",
    "0.3.2.10-basalto-2",
    "0.3.2.10-basalto-3",
    "0.3.2.10-basalto-4",
    "0.3.2.10-basalto-5",
];
// Embedded payloads are `static` so the bytes exist once in the binary.
static LIBRARY: &[u8] = include_bytes!("../../assets/backends/vkbasalt/libvkbasalt.so");
const NOTICES: &str = include_str!("../../assets/backends/vkbasalt/NOTICES.txt");
const PROVENANCE: &str = include_str!("../../assets/backends/vkbasalt/PROVENANCE.md");
const LAYER: &str = r#"{
  "file_format_version": "1.0.0",
  "layer": {
    "name": "VK_LAYER_VKBASALT_post_processing", "type": "GLOBAL",
    "library_path": "../libvkbasalt.so", "api_version": "1.3.223",
    "implementation_version": "1", "description": "vkBasalt - Basalto variant",
    "functions": {"vkGetInstanceProcAddr": "vkBasalt_GetInstanceProcAddr", "vkGetDeviceProcAddr": "vkBasalt_GetDeviceProcAddr"},
    "enable_environment": {"ENABLE_VKBASALT": "1"},
    "disable_environment": {"DISABLE_VKBASALT": "1"}
  }
}
"#;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Selection {
    revision: String,
    enabled: bool,
}

/// What the stored selection says about the build this Basalto includes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    /// Nothing is stored: the user has not chosen yet.
    None,
    /// The choice was made for this revision.
    Current { enabled: bool },
    /// The choice was made for an earlier Basalto build (`SUPERSEDED_REVISIONS`).
    Earlier { enabled: bool },
    /// The selection names a revision this Basalto does not know.
    Foreign,
}

impl Choice {
    /// Whether this build is selected for launches. A choice made for an
    /// earlier build does not select this one; a foreign selection is refused.
    fn enabled(self) -> Result<bool, String> {
        match self {
            Self::Current { enabled } => Ok(enabled),
            Self::None | Self::Earlier { .. } => Ok(false),
            Self::Foreign => Err("Managed backend selection belongs to another revision; explicit migration is required.".into()),
        }
    }
}

/// The upstream vkBasalt version of this build: `REVISION` without Basalto's
/// own suffix.
fn upstream_version() -> &'static str {
    REVISION
        .split_once('-')
        .map_or(REVISION, |(version, _)| version)
}

pub trait RuntimeDependencyProbe: Send + Sync {
    fn check(&self, library: &Path) -> Result<(), String>;
}

/// Asks the host's dynamic loader; see `loader_probe`.
pub struct LinuxDependencyProbe;
impl RuntimeDependencyProbe for LinuxDependencyProbe {
    fn check(&self, library: &Path) -> Result<(), String> {
        check_libraries(library, None).map_err(|fault| loader_fault_message(library, fault))
    }
}

/// A loader fault in the managed build's words, as the backend panel shows
/// it. What it offers instead is a vkBasalt installed on the system.
fn loader_fault_message(library: &Path, fault: LoaderFault) -> String {
    match fault {
        LoaderFault::UnsupportedPlatform => "The managed build requires Linux x86-64 with glibc. Use a system backend on this platform.".into(),
        LoaderFault::LoaderMissing => "The x86-64 glibc loader is missing. Use a system backend for this environment.".into(),
        LoaderFault::NotStarted(error) => format!("Cannot check runtime dependencies: {error}"),
        LoaderFault::Unresolved { detail } => format!("Host libraries cannot load the bundled tool {}: {}. Update the distribution libraries or use a compatible system runtime.", library.display(), detail),
        LoaderFault::Incomplete(outcome) => format!("Runtime dependency check did not complete: {outcome:?}"),
    }
}

pub struct ManagedVkBasaltStore {
    application_data: PathBuf,
    probe: Arc<dyn RuntimeDependencyProbe>,
}

impl ManagedVkBasaltStore {
    pub fn new(application_data: impl Into<PathBuf>) -> Self {
        Self::with_probe(application_data, Arc::new(LinuxDependencyProbe))
    }
    pub fn with_probe(
        application_data: impl Into<PathBuf>,
        probe: Arc<dyn RuntimeDependencyProbe>,
    ) -> Self {
        Self {
            application_data: application_data.into(),
            probe,
        }
    }
    fn base(&self) -> PathBuf {
        self.application_data.join("backends/vkbasalt")
    }
    pub fn root(&self) -> PathBuf {
        self.base().join(REVISION)
    }
    fn selection_path(&self) -> PathBuf {
        self.base().join("selection.json")
    }
    fn files(&self) -> [(&str, &[u8]); 4] {
        [
            ("libvkbasalt.so", LIBRARY),
            ("layers/vkBasalt.json", LAYER.as_bytes()),
            ("NOTICES.txt", NOTICES.as_bytes()),
            ("PROVENANCE.md", PROVENANCE.as_bytes()),
        ]
    }
    fn directories(&self, create: bool) -> Result<(), String> {
        if !is_plain_absolute(&self.application_data) {
            return Err(
                "Managed runtime requires an absolute application-data root without traversal."
                    .into(),
            );
        }
        if create {
            fs::create_dir_all(&self.application_data).map_err(to_message)?;
        }
        let relative = Path::new("backends/vkbasalt").join(REVISION).join("layers");
        ensure_directory_chain(&self.application_data, &relative, create).map_err(|error| {
            match error {
                DirectoryChainError::Redirected(path) => format!(
                    "Managed runtime directory is redirected or invalid: {}",
                    path.display()
                ),
                DirectoryChainError::Io(message) => message,
            }
        })
    }
    fn selection(&self) -> Result<bool, String> {
        self.choice()?.enabled()
    }
    /// Reads the stored selection and classifies it. Every decision about the
    /// user's choice is made from this value.
    fn choice(&self) -> Result<Choice, String> {
        Ok(match self.stored_selection()? {
            None => Choice::None,
            Some(state) if state.revision == REVISION => Choice::Current {
                enabled: state.enabled,
            },
            Some(state) if SUPERSEDED_REVISIONS.contains(&state.revision.as_str()) => {
                Choice::Earlier {
                    enabled: state.enabled,
                }
            }
            Some(_) => Choice::Foreign,
        })
    }
    fn stored_selection(&self) -> Result<Option<Selection>, String> {
        self.directories(false)?;
        let bytes = match read_regular_bounded(&self.selection_path(), 4096) {
            Ok(None) => return Ok(None),
            Ok(Some(bytes)) => bytes,
            Err(BoundedReadError::NotRegular | BoundedReadError::TooLarge) => return Err(
                "Managed backend selection is redirected or oversized; preserve it for inspection."
                    .into(),
            ),
            Err(BoundedReadError::Io(error)) => return Err(to_message(error)),
        };
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| format!("Invalid managed backend selection: {e}"))
    }
    fn verify(&self, require_all: bool) -> Result<(), String> {
        self.directories(false)?;
        for (name, bytes) in self.files() {
            if !verify_file(&self.root().join(name), bytes)? && require_all {
                return Err(format!("Managed backend file is missing: {name}. Disable and enable again to restore missing files."));
            }
        }
        Ok(())
    }
    pub fn active(&self) -> Result<Option<PathBuf>, String> {
        if !self.selection()? {
            return Ok(None);
        }
        if !bundled_payloads_supported() {
            return Err("The enabled managed runtime is not supported on this platform. Disable it to use an external backend.".into());
        }
        self.verify(true)?;
        Ok(Some(self.root().join("layers")))
    }
    pub fn inspect(&self) -> ManagedBackendStatus {
        let choice = self.choice();
        let update_available = matches!(choice, Ok(Choice::Earlier { .. }));
        let selected = choice.and_then(Choice::enabled);
        let enabled = selected.as_ref().copied().unwrap_or(false);
        let check = selected.and_then(|_| self.verify(enabled));
        let supported = bundled_payloads_supported();
        let (integrity, message) = match check {
            Err(e) => (ManagedBackendIntegrity::NeedsAttention, e),
            Ok(()) if !supported => (ManagedBackendIntegrity::Unsupported, "Bundled runtime requires Linux x86-64 glibc; use an external backend on this platform.".into()),
            Ok(()) if enabled => (ManagedBackendIntegrity::Verified, "Managed files verified. Enabled for future native x86-64 launches. Rendering is not yet verified for your game.".into()),
            Ok(()) if update_available => (ManagedBackendIntegrity::Bundled, "An updated build is included: in-game overlay (press End) with preset switching and effects to try from your library. Enable to switch to it; the previous build's files are kept.".into()),
            Ok(()) => (ManagedBackendIntegrity::Bundled, "Offline payload included. Enable checks host libraries and selects this private backend for Basalto launches; no system installation or download.".into()),
        };
        ManagedBackendStatus {
            version: upstream_version().into(),
            revision: REVISION.into(),
            platform: "Linux x86-64 / glibc; native programs and launch scripts".into(),
            payload_sha256: PAYLOAD_SHA256.into(),
            payload_bytes: LIBRARY.len(),
            destination: self.root(),
            enabled,
            can_enable: supported && integrity == ManagedBackendIntegrity::Bundled,
            update_available,
            integrity,
            message,
            notices: format!("{PROVENANCE}\n\n{NOTICES}"),
        }
    }
    pub fn enable(&self, reviewed_revision: &str) -> Result<(), String> {
        if !bundled_payloads_supported() {
            return Err("The managed payload is supported only on Linux x86-64 glibc.".into());
        }
        if reviewed_revision != REVISION {
            return Err("Backend revision changed; refresh and review again.".into());
        }
        self.selection()?;
        embedded_library_verified()?;
        self.verify(false)?;
        self.directories(true)?;
        for (name, bytes) in self.files() {
            let path = self.root().join(name);
            if !verify_file(&path, bytes)? {
                publish(&path, bytes, Placement::CreateNew, None)?;
            }
        }
        self.probe.check(&self.root().join("libvkbasalt.so"))?;
        self.write_selection(true)
    }
    /// The included build is on unless the user turned it off: with no stored
    /// choice it is enabled, and an enabled earlier revision moves to this one. A
    /// "disabled" choice, for this or an earlier revision, is kept. Returns whether
    /// it enabled the build.
    pub fn enable_by_default(&self) -> Result<bool, String> {
        let default_on = match self.choice()? {
            Choice::None | Choice::Earlier { enabled: true } => true,
            Choice::Earlier { enabled: false } | Choice::Current { .. } | Choice::Foreign => false,
        };
        if !default_on || !bundled_payloads_supported() {
            return Ok(false);
        }
        self.enable(REVISION)?;
        Ok(true)
    }
    pub fn disable(&self) -> Result<(), String> {
        // Allow disabling a selected runtime with missing/altered payload files.
        // Redirected or invalid selection state still requires inspection.
        self.selection()?;
        self.directories(true)?;
        self.write_selection(false)
    }
    fn write_selection(&self, enabled: bool) -> Result<(), String> {
        let bytes = serde_json::to_vec(&Selection {
            revision: REVISION.into(),
            enabled,
        })
        .map_err(to_message)?;
        publish(&self.selection_path(), &bytes, Placement::Replace, None)
    }
}

pub fn active_managed_vkbasalt(context: &SystemContext) -> Result<Option<PathBuf>, String> {
    if context.application_data_directory.as_os_str().is_empty() {
        return Ok(None);
    }
    ManagedVkBasaltStore::new(&context.application_data_directory).active()
}

/// Re-reads installed bytes on every call: installed files are never trusted
/// from an earlier check. `Ok(false)` means absent.
fn verify_file(path: &Path, expected: &[u8]) -> Result<bool, String> {
    match check_exact_file(path, expected)? {
        ExactFile::Absent => Ok(false),
        ExactFile::Matches => Ok(true),
        ExactFile::Modified => Err(format!(
            "Managed file was changed or redirected; preserved: {}",
            path.display()
        )),
    }
}

/// The embedded library cannot change at runtime, so its checksum against the
/// reviewed `PAYLOAD_SHA256` is computed once per process.
fn embedded_library_verified() -> Result<(), String> {
    static VERIFIED: OnceLock<bool> = OnceLock::new();
    if *VERIFIED.get_or_init(|| format!("{:x}", Sha256::digest(LIBRARY)) == PAYLOAD_SHA256) {
        Ok(())
    } else {
        Err("Bundled backend checksum mismatch.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Probe(bool);
    impl RuntimeDependencyProbe for Probe {
        fn check(&self, _: &Path) -> Result<(), String> {
            if self.0 {
                Ok(())
            } else {
                Err("test host dependency missing".into())
            }
        }
    }
    fn fixture() -> (tempfile::TempDir, ManagedVkBasaltStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = ManagedVkBasaltStore::with_probe(dir.path(), Arc::new(Probe(true)));
        (dir, store)
    }
    #[test]
    fn loader_faults_keep_their_wording_for_the_managed_build() {
        let library = Path::new("/data/libvkbasalt.so");
        let message = |fault| loader_fault_message(library, fault);
        assert_eq!(message(LoaderFault::UnsupportedPlatform), "The managed build requires Linux x86-64 with glibc. Use a system backend on this platform.");
        assert_eq!(
            message(LoaderFault::LoaderMissing),
            "The x86-64 glibc loader is missing. Use a system backend for this environment."
        );
        assert_eq!(
            message(LoaderFault::NotStarted(std::io::Error::other("no loader"))),
            "Cannot check runtime dependencies: no loader"
        );
        assert_eq!(message(LoaderFault::Unresolved { detail: "libX.so: not found".into() }), "Host libraries cannot load the bundled tool /data/libvkbasalt.so: libX.so: not found. Update the distribution libraries or use a compatible system runtime.");
        assert_eq!(
            message(LoaderFault::Incomplete(Ok(None))),
            "Runtime dependency check did not complete: Ok(None)"
        );
    }
    #[test]
    fn embedded_payload_hash_and_manifest_are_consistent() {
        assert_eq!(format!("{:x}", Sha256::digest(LIBRARY)), PAYLOAD_SHA256);
        assert_eq!(&LIBRARY[..4], b"\x7fELF");
        assert_eq!(LIBRARY[4], 2);
        let layer: serde_json::Value = serde_json::from_str(LAYER).unwrap();
        assert_eq!(layer["layer"]["library_path"], "../libvkbasalt.so");
        assert!(NOTICES.contains("BSD-3-Clause"));
        assert!(PROVENANCE.contains(REVISION) && PROVENANCE.contains(PAYLOAD_SHA256));
    }
    #[test]
    fn the_status_version_is_the_upstream_part_of_the_revision() {
        let (_dir, store) = fixture();
        let version = store.inspect().version;
        assert!(!version.is_empty());
        assert!(version.chars().all(|c| c.is_ascii_digit() || c == '.'));
        assert!(REVISION
            .strip_prefix(&version)
            .is_some_and(|suffix| suffix.starts_with("-basalto-")));
    }
    #[test]
    fn status_json_keeps_field_names_and_integrity_strings() {
        let (_dir, store) = fixture();
        let json = serde_json::to_value(store.inspect()).unwrap();
        let mut keys: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "canEnable",
                "destination",
                "enabled",
                "integrity",
                "message",
                "notices",
                "payloadBytes",
                "payloadSha256",
                "platform",
                "revision",
                "updateAvailable",
                "version",
            ]
        );
        let expected = if json["canEnable"] == true {
            "bundled"
        } else {
            "unsupported"
        };
        assert_eq!(json["integrity"], expected);
        for (integrity, text) in [
            (ManagedBackendIntegrity::NeedsAttention, "needsAttention"),
            (ManagedBackendIntegrity::Unsupported, "unsupported"),
            (ManagedBackendIntegrity::Verified, "verified"),
            (ManagedBackendIntegrity::Bundled, "bundled"),
        ] {
            assert_eq!(serde_json::to_value(integrity).unwrap(), text);
        }
    }
    #[test]
    fn inspect_is_read_only_and_enable_disable_restart_are_repeatable() {
        let (dir, store) = fixture();
        assert!(store.inspect().can_enable);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        store.enable(REVISION).unwrap();
        store.enable(REVISION).unwrap();
        assert!(store.inspect().enabled);
        let restarted = ManagedVkBasaltStore::new(dir.path());
        assert!(restarted.active().unwrap().is_some());
        store.disable().unwrap();
        store.disable().unwrap();
        assert!(store.active().unwrap().is_none());
        assert!(store.root().join("libvkbasalt.so").is_file());
        store.enable(REVISION).unwrap();
        assert!(store.active().unwrap().is_some());
        assert!(!dir.path().join("vulkan").exists());
    }
    #[test]
    fn failed_probe_or_stale_review_never_selects_runtime() {
        let (dir, store) = fixture();
        assert!(store.enable("unknown").is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        let fail = ManagedVkBasaltStore::with_probe(dir.path(), Arc::new(Probe(false)));
        assert!(fail.enable(REVISION).unwrap_err().contains("dependency"));
        assert!(fail.active().unwrap().is_none());
        assert!(!fail.selection_path().exists());
        store.enable(REVISION).unwrap();
        assert!(store.active().unwrap().is_some());
    }
    #[test]
    fn modified_files_are_preserved_and_active_runtime_fails_closed() {
        let (_dir, store) = fixture();
        store.enable(REVISION).unwrap();
        let path = store.root().join("layers/vkBasalt.json");
        fs::write(&path, "modified").unwrap();
        assert!(store.active().is_err());
        assert_eq!(
            store.inspect().integrity,
            ManagedBackendIntegrity::NeedsAttention
        );
        assert!(store.enable(REVISION).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "modified");
        store.disable().unwrap();
        assert!(store.active().unwrap().is_none());
    }
    #[test]
    fn missing_files_require_explicit_restoration_and_never_reappear_on_read() {
        let (_dir, store) = fixture();
        store.enable(REVISION).unwrap();
        let path = store.root().join("libvkbasalt.so");
        fs::remove_file(&path).unwrap();
        assert!(store.active().is_err());
        assert!(!path.exists());
        store.disable().unwrap();
        store.enable(REVISION).unwrap();
        assert!(path.is_file());
    }
    #[test]
    fn superseded_selection_reads_as_disabled_until_enabled_again() {
        let (_dir, store) = fixture();
        fs::create_dir_all(store.base()).unwrap();
        fs::write(
            store.selection_path(),
            format!(
                r#"{{"revision":"{}","enabled":true}}"#,
                SUPERSEDED_REVISIONS[0]
            ),
        )
        .unwrap();
        assert_eq!(store.active(), Ok(None));
        let status = store.inspect();
        assert!(!status.enabled && status.can_enable && status.update_available);
        assert!(status.message.contains("updated build"));
        store.enable(REVISION).unwrap();
        assert!(store.active().unwrap().is_some());
        assert!(!store.inspect().update_available);
    }
    #[test]
    fn enabled_by_default_unless_the_user_turned_it_off() {
        let (_dir, store) = fixture();
        if !bundled_payloads_supported() {
            assert_eq!(store.enable_by_default(), Ok(false));
            return;
        }
        assert_eq!(store.enable_by_default(), Ok(true));
        assert!(store.active().unwrap().is_some());
        assert_eq!(store.enable_by_default(), Ok(false), "already on");
        store.disable().unwrap();
        assert_eq!(store.enable_by_default(), Ok(false));
        assert!(store.active().unwrap().is_none(), "an explicit off is kept");
        let earlier = |enabled: bool| {
            fs::write(
                store.selection_path(),
                format!(
                    r#"{{"revision":"{}","enabled":{enabled}}}"#,
                    SUPERSEDED_REVISIONS[SUPERSEDED_REVISIONS.len() - 1]
                ),
            )
            .unwrap()
        };
        earlier(false);
        assert_eq!(store.enable_by_default(), Ok(false));
        assert!(store.inspect().update_available);
        earlier(true);
        assert_eq!(store.enable_by_default(), Ok(true));
        assert!(store.active().unwrap().is_some());
        let (dir, _) = fixture();
        let failing = ManagedVkBasaltStore::with_probe(dir.path(), Arc::new(Probe(false)));
        assert!(failing.enable_by_default().is_err());
        assert!(failing.active().unwrap().is_none());
    }
    #[test]
    fn a_selection_of_an_unknown_revision_is_left_alone_at_startup_and_refused_elsewhere() {
        let (_dir, store) = fixture();
        fs::create_dir_all(store.base()).unwrap();
        let foreign = br#"{"revision":"9.9-someone-else","enabled":true}"#;
        fs::write(store.selection_path(), foreign).unwrap();

        // Startup neither enables over it nor reports an error.
        assert_eq!(store.enable_by_default(), Ok(false));
        assert_eq!(fs::read(store.selection_path()).unwrap(), foreign);
        // Every explicit operation refuses it, and the status says why.
        for refused in [
            store.active().map(|_| ()),
            store.enable(REVISION),
            store.disable(),
        ] {
            assert!(refused.unwrap_err().contains("another revision"));
        }
        let status = store.inspect();
        assert_eq!(status.integrity, ManagedBackendIntegrity::NeedsAttention);
        assert!(!status.enabled && !status.can_enable && !status.update_available);
        assert!(status.message.contains("another revision"));
        assert_eq!(fs::read(store.selection_path()).unwrap(), foreign);
    }
    #[test]
    fn invalid_state_is_bounded_and_not_replaced() {
        let (_dir, store) = fixture();
        store.enable(REVISION).unwrap();
        for bytes in [
            b"invalid".to_vec(),
            vec![b'x'; 4097],
            br#"{"revision":"old","enabled":true}"#.to_vec(),
        ] {
            fs::write(store.selection_path(), &bytes).unwrap();
            assert!(store.active().is_err());
            assert!(store.disable().is_err());
            assert!(store.enable(REVISION).is_err());
            assert_eq!(fs::read(store.selection_path()).unwrap(), bytes);
        }
    }
    #[test]
    fn redirected_paths_are_rejected_without_writes_through_links() {
        use std::os::unix::fs::symlink;
        let (dir, store) = fixture();
        let outside = tempfile::tempdir().unwrap();
        symlink(outside.path(), dir.path().join("backends")).unwrap();
        assert!(store.enable(REVISION).is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
        fs::remove_file(dir.path().join("backends")).unwrap();
        store.enable(REVISION).unwrap();
        let lib = store.root().join("libvkbasalt.so");
        fs::remove_file(&lib).unwrap();
        symlink(outside.path().join("absent.so"), &lib).unwrap();
        assert!(store.active().is_err());
        assert!(store.enable(REVISION).is_err());
        assert!(!outside.path().join("absent.so").exists());
    }
    #[test]
    fn traversal_and_relative_roots_are_rejected() {
        for path in ["relative", "/tmp/one/../two"] {
            let store = ManagedVkBasaltStore::new(path);
            assert!(store.enable(REVISION).is_err());
            assert!(!store.inspect().can_enable);
        }
    }
}
