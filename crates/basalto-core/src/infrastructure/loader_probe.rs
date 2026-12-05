//! Asks the host's dynamic loader whether it can resolve every library an
//! included binary needs. The loader's `--list` mode resolves dependencies
//! without calling the binary's constructors or any other code in it. Only
//! checksum-verified files Basalto wrote itself are passed to it.
//!
//! The outcome is structured: the callers (the managed vkBasalt build, the
//! included preview tools) each word it for what their user can do next.
use super::{
    bundled_payloads_supported,
    process_guard::{wait_bounded, OwnedChild},
};
use std::{
    io::{self, Read},
    path::Path,
    process::{Command, ExitStatus, Stdio},
    time::Duration,
};

const LOADER: &str = "/lib64/ld-linux-x86-64.so.2";
const LIMIT: Duration = Duration::from_secs(5);
/// What is kept of the loader's own explanation.
const DETAIL_BYTES: u64 = 16 * 1024;

/// Why the loader did not confirm that a binary's libraries resolve.
#[derive(Debug)]
pub(super) enum LoaderFault {
    /// This build of Basalto is not for Linux x86-64 with glibc, which the
    /// included binaries are.
    UnsupportedPlatform,
    /// The x86-64 glibc loader is not installed.
    LoaderMissing,
    /// The loader could not be started.
    NotStarted(io::Error),
    /// The loader ran and reported what it cannot load, in `detail`.
    Unresolved { detail: String },
    /// The wait for the loader ended without an exit status. Holds what the
    /// wait returned: `Ok(None)` when the time limit passed.
    Incomplete(io::Result<Option<ExitStatus>>),
}

/// `search` is a directory the loader looks in first, as `LD_LIBRARY_PATH`
/// would make it.
pub(super) fn check_libraries(binary: &Path, search: Option<&Path>) -> Result<(), LoaderFault> {
    if !bundled_payloads_supported() {
        return Err(LoaderFault::UnsupportedPlatform);
    }
    let loader = Path::new(LOADER);
    if !loader.is_file() {
        return Err(LoaderFault::LoaderMissing);
    }
    let mut command = Command::new(loader);
    if let Some(search) = search {
        command.arg("--library-path").arg(search);
    }
    let mut process = OwnedChild(
        command
            .arg("--list")
            .arg(binary)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(LoaderFault::NotStarted)?,
    );
    match wait_bounded(&mut process.0, LIMIT, None) {
        Ok(Some(status)) if status.success() => Ok(()),
        Ok(Some(_)) => {
            let mut detail = String::new();
            if let Some(stderr) = process.0.stderr.take() {
                let _ = stderr.take(DETAIL_BYTES).read_to_string(&mut detail);
            }
            Err(LoaderFault::Unresolved {
                detail: detail.trim().to_owned(),
            })
        }
        // Still running, or not observable: its owner kills and reaps it.
        outcome => Err(LoaderFault::Incomplete(outcome)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loader_resolves_a_host_binary_and_explains_what_it_cannot_load() {
        let directory = tempfile::tempdir().unwrap();
        let unloadable = directory.path().join("not-a-library.so");
        std::fs::write(&unloadable, b"not an ELF file").unwrap();
        let refused = check_libraries(&unloadable, Some(directory.path()));
        if !bundled_payloads_supported() {
            assert!(matches!(refused, Err(LoaderFault::UnsupportedPlatform)));
            return;
        }
        if !Path::new(LOADER).is_file() {
            assert!(matches!(refused, Err(LoaderFault::LoaderMissing)));
            return;
        }
        assert!(
            matches!(&refused, Err(LoaderFault::Unresolved { detail }) if detail.contains("not-a-library.so")),
            "{refused:?}"
        );
        // This test program is a binary the host has just loaded.
        let itself = std::env::current_exe().unwrap();
        assert!(matches!(check_libraries(&itself, None), Ok(())));
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }
}
