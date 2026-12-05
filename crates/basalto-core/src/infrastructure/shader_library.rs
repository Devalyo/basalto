use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};

use super::fs_guard::to_message;
use crate::application::ShaderLibrary;
use crate::domain::ShaderId;

const MAX_SHADER_SOURCE_BYTES: u64 = 64 * 1024 * 1024;

pub struct LocalShaderLibrary {
    root: PathBuf,
}

impl LocalShaderLibrary {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Whether `path` is `<root>/<id>/<file>`: the only place the library puts
    /// the source of shader `id`.
    fn contains(&self, id: ShaderId, path: &Path) -> bool {
        if !self.root.is_absolute() || !path.is_absolute() {
            return false;
        }
        let Ok(relative) = path.strip_prefix(&self.root) else {
            return false;
        };
        let expected_directory = id.to_string();
        let mut components = relative.components();
        matches!(components.next(), Some(Component::Normal(value)) if value == std::ffi::OsStr::new(&expected_directory))
            && matches!(components.next(), Some(Component::Normal(_)))
            && components.next().is_none()
    }
}

impl ShaderLibrary for LocalShaderLibrary {
    fn import_source(&self, id: ShaderId, source: &Path) -> Result<PathBuf, String> {
        if !self.root.is_absolute() {
            return Err(format!(
                "managed shader library root must be absolute: {}",
                self.root.display()
            ));
        }
        let metadata = source.metadata().map_err(|error| {
            format!("cannot inspect shader source {}: {error}", source.display())
        })?;
        if !metadata.is_file() {
            return Err(format!(
                "shader source {} is not a regular file",
                source.display()
            ));
        }
        if metadata.len() > MAX_SHADER_SOURCE_BYTES {
            return Err(format!(
                "shader source is larger than the {} MiB import limit",
                MAX_SHADER_SOURCE_BYTES / 1024 / 1024
            ));
        }
        let file_name = source
            .file_name()
            .ok_or_else(|| format!("shader source {} has no file name", source.display()))?;
        let destination = self.root.join(id.to_string()).join(file_name);
        let parent = destination
            .parent()
            .ok_or_else(|| "managed shader destination has no parent".to_string())?;
        fs::create_dir_all(parent).map_err(to_message)?;

        // Not `fs_guard::publish`, which takes the complete bytes: the source is
        // streamed, and the size limit is enforced again while it is copied.
        let temporary = parent.join(format!(".import-{}.tmp", uuid::Uuid::new_v4()));
        let result = (|| {
            let mut input = fs::File::open(source).map_err(to_message)?;
            let mut output = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&temporary)
                .map_err(to_message)?;
            let mut buffer = [0_u8; 64 * 1024];
            let mut copied_bytes = 0_u64;
            loop {
                let count = input.read(&mut buffer).map_err(to_message)?;
                if count == 0 {
                    break;
                }
                copied_bytes += count as u64;
                if copied_bytes > MAX_SHADER_SOURCE_BYTES {
                    return Err(format!(
                        "shader source grew larger than the {} MiB import limit while it was being copied",
                        MAX_SHADER_SOURCE_BYTES / 1024 / 1024
                    ));
                }
                output.write_all(&buffer[..count]).map_err(to_message)?;
            }
            output.sync_all().map_err(to_message)?;
            fs::rename(&temporary, &destination).map_err(to_message)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
            let _ = fs::remove_dir(parent);
        }
        result.map(|()| destination)
    }

    fn discard_source(&self, id: ShaderId, path: &Path) -> Result<(), String> {
        if !self.contains(id, path) {
            return Err(format!(
                "refusing to discard a file outside shader {id}'s managed directory: {}",
                path.display(),
            ));
        }
        let parent = path
            .parent()
            .ok_or_else(|| format!("managed shader path has no parent: {}", path.display()))?;
        if parent.exists() {
            let parent_metadata = fs::symlink_metadata(parent).map_err(to_message)?;
            if parent_metadata.file_type().is_symlink() {
                return Err(format!(
                    "refusing to discard through a symlinked shader directory: {}",
                    parent.display()
                ));
            }
            let canonical_root = fs::canonicalize(&self.root).map_err(to_message)?;
            let canonical_parent = fs::canonicalize(parent).map_err(to_message)?;
            if !canonical_parent.starts_with(canonical_root) {
                return Err(format!(
                    "refusing to discard a shader outside the managed library: {}",
                    path.display()
                ));
            }
        }
        if path.exists() {
            fs::remove_file(path).map_err(to_message)?;
        }
        let _ = fs::remove_dir(parent);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_source_into_an_id_scoped_directory() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("effect.fx");
        fs::write(&source, "technique Demo {}\n").unwrap();
        let library = LocalShaderLibrary::new(directory.path().join("managed"));
        let id = ShaderId::new();

        let imported = library.import_source(id, &source).unwrap();

        assert!(library.contains(id, &imported));
        assert!(imported.ends_with(format!("{id}/effect.fx")));
        assert_eq!(fs::read_to_string(imported).unwrap(), "technique Demo {}\n");
    }

    #[test]
    fn rejects_a_directory_as_source() {
        let directory = tempfile::tempdir().unwrap();
        let library = LocalShaderLibrary::new(directory.path().join("managed"));
        assert!(library
            .import_source(ShaderId::new(), directory.path())
            .unwrap_err()
            .contains("not a regular file"));
    }

    #[test]
    fn rejects_a_source_larger_than_the_import_limit_without_creating_a_copy() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("oversized.fx");
        let source_file = fs::File::create(&source).unwrap();
        source_file.set_len(MAX_SHADER_SOURCE_BYTES + 1).unwrap();
        let root = directory.path().join("managed");
        let library = LocalShaderLibrary::new(&root);

        let error = library.import_source(ShaderId::new(), &source).unwrap_err();

        assert!(error.contains("64 MiB"));
        assert!(!root.exists());
    }

    #[test]
    fn rejects_relative_roots_and_traversal_paths() {
        let relative_library = LocalShaderLibrary::new("managed");
        assert!(relative_library
            .import_source(ShaderId::new(), Path::new("effect.fx"))
            .unwrap_err()
            .contains("must be absolute"));

        let directory = tempfile::tempdir().unwrap();
        let library = LocalShaderLibrary::new(directory.path().join("managed"));
        let id = ShaderId::new();
        let traversal = directory.path().join("managed/id/../../outside/effect.fx");
        assert!(!library.contains(id, &traversal));
        assert!(library
            .discard_source(id, &traversal)
            .unwrap_err()
            .contains("outside"));
    }

    #[test]
    fn refuses_to_discard_a_different_shaders_managed_source() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("effect.fx");
        fs::write(&source, "technique Demo {}\n").unwrap();
        let library = LocalShaderLibrary::new(directory.path().join("managed"));
        let owner = ShaderId::new();
        let different_shader = ShaderId::new();
        let imported = library.import_source(owner, &source).unwrap();

        assert!(!library.contains(different_shader, &imported));
        assert!(library
            .discard_source(different_shader, &imported)
            .unwrap_err()
            .contains("managed directory"));
        assert!(imported.is_file());
    }

    #[test]
    fn refuses_cleanup_through_a_symlinked_shader_directory() {
        use std::os::unix::fs::symlink;

        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("managed");
        let outside = directory.path().join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let outside_file = outside.join("effect.fx");
        fs::write(&outside_file, "keep me").unwrap();
        let id = ShaderId::new();
        symlink(&outside, root.join(id.to_string())).unwrap();
        let apparent_managed_path = root.join(id.to_string()).join("effect.fx");
        let library = LocalShaderLibrary::new(root);

        assert!(library.contains(id, &apparent_managed_path));
        assert!(library
            .discard_source(id, &apparent_managed_path)
            .unwrap_err()
            .contains("symlinked"));
        assert_eq!(fs::read_to_string(outside_file).unwrap(), "keep me");
    }
}
