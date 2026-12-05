//! Shared no-follow filesystem guards for files Basalto owns. Every check looks
//! at the directory entry itself: links are reported, never followed, so a
//! redirected path cannot make Basalto read from or write to another location.
//! Callers turn the structured outcomes into their own user-facing messages.
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::PermissionsExt,
    path::{Component, Path},
};

/// What occupies a path, judged without following a final symbolic link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntryState {
    Absent,
    Directory,
    File {
        len: u64,
    },
    Symlink,
    /// Sockets, devices, FIFOs and other special files.
    Other,
}

/// The single no-follow (`symlink_metadata`) inspection used by managed state.
/// `Absent` only when the OS reports that nothing is there; any other failure
/// is returned so callers fail closed instead of treating it as absence.
pub(crate) fn entry_state(path: &Path) -> io::Result<EntryState> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => Ok(EntryState::Directory),
        Ok(metadata) if metadata.is_file() => Ok(EntryState::File {
            len: metadata.len(),
        }),
        Ok(metadata) if metadata.file_type().is_symlink() => Ok(EntryState::Symlink),
        Ok(_) => Ok(EntryState::Other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(EntryState::Absent),
        Err(error) => Err(error),
    }
}

/// True for an absolute path without `..`, the only form accepted as a root
/// for managed files.
pub(crate) fn is_plain_absolute(path: &Path) -> bool {
    path.is_absolute() && !path.components().any(|part| part == Component::ParentDir)
}

/// Why a directory chain cannot be used.
#[derive(Debug)]
pub(crate) enum DirectoryChainError {
    /// An entry in the chain is a link, file or special file; it is preserved.
    Redirected(std::path::PathBuf),
    Io(String),
}

/// Walks `relative` below `base` one component at a time, refusing anything
/// that is not a real directory. Missing directories are created only when
/// `create` is set; `base` itself is trusted composition-root configuration.
pub(crate) fn ensure_directory_chain(
    base: &Path,
    relative: &Path,
    create: bool,
) -> Result<(), DirectoryChainError> {
    let mut current = base.to_path_buf();
    for part in relative.components() {
        if !matches!(part, Component::Normal(_)) {
            return Err(DirectoryChainError::Redirected(current.join(part)));
        }
        current.push(part);
        match entry_state(&current).map_err(|error| DirectoryChainError::Io(to_message(error)))? {
            EntryState::Directory => {}
            EntryState::Absent if create => fs::create_dir(&current)
                .map_err(|error| DirectoryChainError::Io(to_message(error)))?,
            EntryState::Absent => {}
            _ => return Err(DirectoryChainError::Redirected(current)),
        }
    }
    Ok(())
}

/// Why a bounded regular-file read was refused.
#[derive(Debug)]
pub(crate) enum BoundedReadError {
    /// A link, directory or special file occupies the path.
    NotRegular,
    /// The file is larger than the caller's limit; it was not loaded.
    TooLarge,
    Io(io::Error),
}

/// Reads a regular file of at most `limit` bytes, or `None` when absent. The
/// size is checked before and during the read, so growth cannot exceed it.
pub(crate) fn read_regular_bounded(
    path: &Path,
    limit: u64,
) -> Result<Option<Vec<u8>>, BoundedReadError> {
    match entry_state(path).map_err(BoundedReadError::Io)? {
        EntryState::Absent => return Ok(None),
        EntryState::File { len } if len > limit => return Err(BoundedReadError::TooLarge),
        EntryState::File { .. } => {}
        _ => return Err(BoundedReadError::NotRegular),
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(BoundedReadError::Io)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(BoundedReadError::Io)?;
    if bytes.len() as u64 > limit {
        return Err(BoundedReadError::TooLarge);
    }
    Ok(Some(bytes))
}

/// Result of comparing an installed file with the exact bytes Basalto ships.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExactFile {
    Absent,
    Matches,
    /// Different bytes, a different size, or a link or special file. Preserve it.
    Modified,
}

/// Verifies installed bytes on every call. Never cache this result: it is the
/// integrity guarantee for files that can change at any time on disk.
pub(crate) fn check_exact_file(path: &Path, expected: &[u8]) -> Result<ExactFile, String> {
    match read_regular_bounded(path, expected.len() as u64) {
        Ok(None) => Ok(ExactFile::Absent),
        Ok(Some(actual)) if actual == expected => Ok(ExactFile::Matches),
        Ok(Some(_)) | Err(BoundedReadError::NotRegular | BoundedReadError::TooLarge) => {
            Ok(ExactFile::Modified)
        }
        Err(BoundedReadError::Io(error)) => Err(to_message(error)),
    }
}

/// How `publish` places the completed file at its final path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Placement {
    /// Hard-link into place: an existing entry is never replaced; the link fails.
    CreateNew,
    /// Rename over the destination: used only for Basalto's own state records.
    Replace,
}

/// Writes a complete temporary copy beside `path`, syncs it, then publishes it.
/// An interrupted write never leaves a short file at the final path.
pub(crate) fn publish(
    path: &Path,
    bytes: &[u8],
    placement: Placement,
    unix_mode: Option<u32>,
) -> Result<(), String> {
    let temporary = path.with_file_name(format!(".basalto-{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(to_message)?;
        file.write_all(bytes).map_err(to_message)?;
        if let Some(mode) = unix_mode {
            file.set_permissions(fs::Permissions::from_mode(mode))
                .map_err(to_message)?;
        }
        file.sync_all().map_err(to_message)?;
        match placement {
            Placement::CreateNew => fs::hard_link(&temporary, path).map_err(to_message),
            Placement::Replace => fs::rename(&temporary, path).map_err(to_message),
        }
    })();
    let _ = fs::remove_file(&temporary);
    result
}

/// The string form used by infrastructure ports for operating-system and
/// encoding failures.
pub(crate) fn to_message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_files_are_absent_matching_or_modified_and_reads_are_bounded() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("payload");
        assert_eq!(
            check_exact_file(&path, b"bytes").unwrap(),
            ExactFile::Absent
        );
        publish(&path, b"bytes", Placement::CreateNew, None).unwrap();
        assert_eq!(
            check_exact_file(&path, b"bytes").unwrap(),
            ExactFile::Matches
        );
        assert_eq!(
            check_exact_file(&path, b"other").unwrap(),
            ExactFile::Modified
        );
        assert_eq!(
            check_exact_file(&path, b"byte").unwrap(),
            ExactFile::Modified
        );
        assert!(publish(&path, b"again", Placement::CreateNew, None).is_err());
        publish(&path, b"again", Placement::Replace, None).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"again");
        assert!(matches!(
            read_regular_bounded(&path, 4),
            Err(BoundedReadError::TooLarge)
        ));
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn links_are_reported_not_followed() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("target");
        fs::write(&target, b"bytes").unwrap();
        let link = directory.path().join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_eq!(entry_state(&link).unwrap(), EntryState::Symlink);
        assert_eq!(
            check_exact_file(&link, b"bytes").unwrap(),
            ExactFile::Modified
        );
        assert!(matches!(
            ensure_directory_chain(directory.path(), Path::new("link/child"), true),
            Err(DirectoryChainError::Redirected(path)) if path == link
        ));
        assert!(!target.with_file_name("child").exists());
    }

    #[test]
    fn roots_must_be_absolute_without_traversal() {
        assert!(is_plain_absolute(Path::new("/data/basalto")));
        assert!(!is_plain_absolute(Path::new("relative")));
        assert!(!is_plain_absolute(Path::new("/data/../other")));
    }
}
