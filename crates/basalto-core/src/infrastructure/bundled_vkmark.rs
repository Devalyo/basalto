//! Fixed, offline preview tool. No global install or runtime archive extraction.
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use super::{
    bundled_payloads_supported,
    fs_guard::{
        check_exact_file, ensure_directory_chain, is_plain_absolute, publish, to_message,
        DirectoryChainError, ExactFile, Placement,
    },
    loader_probe::{check_libraries, LoaderFault},
};
#[path = "vkmark_files.rs"]
mod payload;

pub(super) const REVISION: &str = "2025.01-basalto-window-3";
pub(super) fn root(app: &Path) -> PathBuf {
    app.join("preview-tools/vkmark").join(REVISION)
}
pub(super) fn program(app: &Path) -> Option<PathBuf> {
    bundled_payloads_supported().then(|| root(app).join("vkmark"))
}

pub(super) fn materialize(app: &Path) -> Result<PathBuf, String> {
    if !bundled_payloads_supported() {
        return Err("Bundled vkmark requires Linux x86-64/glibc; use an installed scene tool on this platform.".into());
    }
    if !is_plain_absolute(app) {
        return Err("Preview tool root must be absolute without traversal.".into());
    }
    embedded_payload_verified()?;
    fs::create_dir_all(app).map_err(to_message)?;
    let root = root(app);
    for &(name, bytes, _) in payload::FILES {
        let path = root.join(name);
        let relative = path
            .parent()
            .ok_or("Invalid tool path")?
            .strip_prefix(app)
            .map_err(to_message)?;
        ensure_directory_chain(app, relative, true).map_err(|error| match error {
            DirectoryChainError::Redirected(directory) => format!(
                "Preview tool directory is redirected or invalid; preserved: {}",
                directory.display()
            ),
            DirectoryChainError::Io(message) => message,
        })?;
        // Installed files are re-verified on every start; only the embedded
        // payload's self-check is cached.
        match check_exact_file(&path, bytes)? {
            ExactFile::Matches => {}
            ExactFile::Absent => {
                let executable = matches!(name, "vkmark" | "basalto-preview-window");
                publish(
                    &path,
                    bytes,
                    Placement::CreateNew,
                    Some(if executable { 0o700 } else { 0o600 }),
                )?
            }
            ExactFile::Modified => return Err(modified(&path)),
        }
    }
    Ok(root)
}

/// The embedded payload (about 17 MB) cannot change at runtime, so its
/// checksum self-check runs once per process instead of on every preview.
fn embedded_payload_verified() -> Result<(), String> {
    static CHECK: OnceLock<Result<(), String>> = OnceLock::new();
    CHECK
        .get_or_init(|| {
            for &(name, bytes, expected) in payload::FILES {
                if format!("{:x}", Sha256::digest(bytes)) != expected {
                    return Err(format!("Embedded vkmark integrity check failed: {name}"));
                }
            }
            Ok(())
        })
        .clone()
}

/// Whether the host can load `binary`, one of the included preview tools;
/// `search` as for `loader_probe::check_libraries`. `otherwise` is what the
/// user can choose instead, as a clause that completes a sentence: the scene
/// tool and the comparison window have different alternatives.
pub(super) fn check_loadable(
    binary: &Path,
    search: Option<&Path>,
    otherwise: &str,
) -> Result<(), String> {
    check_libraries(binary, search).map_err(|fault| loader_fault_message(binary, fault, otherwise))
}

fn loader_fault_message(binary: &Path, fault: LoaderFault, otherwise: &str) -> String {
    let tool = binary.display();
    match fault {
        LoaderFault::UnsupportedPlatform => format!("The included preview tools require Linux x86-64 with glibc; {otherwise} on this platform."),
        LoaderFault::LoaderMissing => format!("The x86-64 glibc loader is missing, so the included preview tools cannot run; {otherwise}."),
        LoaderFault::NotStarted(error) => format!("Cannot check the libraries of the included preview tool {tool}: {error}"),
        LoaderFault::Unresolved { detail } => format!("Host libraries cannot load the included preview tool {tool}: {detail}. Update the distribution libraries, or {otherwise}."),
        LoaderFault::Incomplete(Err(error)) => format!("The library check of the included preview tool {tool} did not complete: {error}"),
        LoaderFault::Incomplete(Ok(_)) => format!("The library check of the included preview tool {tool} did not complete in time."),
    }
}

fn modified(path: &Path) -> String {
    format!("Bundled vkmark file was modified or redirected; preserved, not overwritten: {}. Move the affected version directory aside to restore the included copy.", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::report_skipped;

    /// Why a test that writes the included preview tools did not run.
    const UNSUPPORTED_HOST: &str = "the included preview tools need Linux x86-64 with glibc";

    #[test]
    fn embedded_payload_is_complete_and_checksum_verified() {
        for &(name, bytes, expected) in payload::FILES {
            assert_eq!(format!("{:x}", Sha256::digest(bytes)), expected, "{name}");
            assert!(!name.contains("..") && !name.starts_with('/'));
        }
        for name in [
            "vkmark",
            "basalto-preview-window",
            "preview-window.c",
            "xcb.so",
            "source.tar.gz",
            "NOTICES.txt",
            "BUILD.txt",
            "licenses/LGPL-2.1.txt",
            "manifest.json",
            "data/models/basalto-knot.obj",
            "fonts/archivo-latin-variable.ttf",
            "fonts/jetbrains-mono-latin-variable.ttf",
            "licenses/OFL-Archivo.txt",
            "licenses/OFL-JetBrains-Mono.txt",
        ] {
            assert!(payload::FILES.iter().any(|(n, _, _)| *n == name));
        }
        assert!(!payload::FILES
            .iter()
            .any(|(n, _, _)| n.contains("cat.3ds") || n.contains("crate-base")));
    }
    #[test]
    fn loader_faults_name_the_preview_tool_and_what_to_choose_instead() {
        let tool = Path::new("/data/vkmark");
        let message = |fault| loader_fault_message(tool, fault, "choose captured mode");
        assert_eq!(
            message(LoaderFault::UnsupportedPlatform),
            "The included preview tools require Linux x86-64 with glibc; choose captured mode on this platform."
        );
        assert_eq!(
            message(LoaderFault::LoaderMissing),
            "The x86-64 glibc loader is missing, so the included preview tools cannot run; choose captured mode."
        );
        assert_eq!(
            message(LoaderFault::NotStarted(std::io::Error::other("no loader"))),
            "Cannot check the libraries of the included preview tool /data/vkmark: no loader"
        );
        assert_eq!(
            message(LoaderFault::Unresolved { detail: "libX.so: not found".into() }),
            "Host libraries cannot load the included preview tool /data/vkmark: libX.so: not found. Update the distribution libraries, or choose captured mode."
        );
        assert_eq!(
            message(LoaderFault::Incomplete(Err(std::io::Error::other("lost")))),
            "The library check of the included preview tool /data/vkmark did not complete: lost"
        );
        assert_eq!(
            message(LoaderFault::Incomplete(Ok(None))),
            "The library check of the included preview tool /data/vkmark did not complete in time."
        );
    }
    #[test]
    fn materialization_is_idempotent_and_preserves_modified_files() {
        if !bundled_payloads_supported() {
            return report_skipped(
                "materialization_is_idempotent_and_preserves_modified_files",
                UNSUPPORTED_HOST,
            );
        }
        let tmp = tempfile::tempdir().unwrap();
        assert!(!root(tmp.path()).exists()); // readiness does not extract
        let path = program(tmp.path()).unwrap();
        assert!(!path.exists());
        materialize(tmp.path()).unwrap();
        materialize(tmp.path()).unwrap();
        let leftovers = fs::read_dir(root(tmp.path()))
            .unwrap()
            .filter(|entry| {
                entry
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".tmp")
            })
            .count();
        assert_eq!(leftovers, 0, "temporary copies must not remain");
        fs::write(&path, b"local modification").unwrap();
        assert!(materialize(tmp.path()).unwrap_err().contains("preserved"));
        assert_eq!(fs::read(path).unwrap(), b"local modification");
    }
    #[test]
    fn redirected_bundle_parent_is_rejected() {
        if !bundled_payloads_supported() {
            return report_skipped("redirected_bundle_parent_is_rejected", UNSUPPORTED_HOST);
        }
        let tmp = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), tmp.path().join("preview-tools")).unwrap();
        assert!(materialize(tmp.path()).unwrap_err().contains("redirected"));
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
        assert!(materialize(Path::new("relative")).is_err());
    }
}
