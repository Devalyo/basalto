use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use super::fs_guard::{publish, Placement};
use crate::application::CatalogRepository;
use crate::{
    domain::{Catalog, Validate},
    error::AppError,
};

// Fail explicitly rather than allocating without a bound or replacing unreadable
// data with an apparently empty library. This is not an item-count limit.
const MAX_CATALOG_BYTES: u64 = 32 * 1024 * 1024;

pub struct JsonCatalogRepository {
    path: PathBuf,
}

impl JsonCatalogRepository {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl CatalogRepository for JsonCatalogRepository {
    fn load(&self) -> Result<Catalog, AppError> {
        let metadata = match fs::symlink_metadata(&self.path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Catalog::default())
            }
            Err(error) => return Err(persistence_error(error)),
        };
        if !metadata.is_file() {
            return Err(AppError::Persistence("Catalog must be a regular file, not a directory or symbolic link. Existing data was preserved.".into()));
        }
        if metadata.len() > MAX_CATALOG_BYTES {
            return Err(catalog_size_error());
        }
        let mut bytes = Vec::new();
        fs::File::open(&self.path)
            .map_err(persistence_error)?
            .take(MAX_CATALOG_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(persistence_error)?;
        if bytes.len() as u64 > MAX_CATALOG_BYTES {
            return Err(catalog_size_error());
        }
        let catalog: Catalog = serde_json::from_slice(&bytes).map_err(persistence_error)?;
        catalog.validate().map_err(AppError::Validation)?;
        Ok(catalog)
    }

    fn save(&self, catalog: &Catalog) -> Result<(), AppError> {
        catalog.validate().map_err(AppError::Validation)?;
        let mut bytes = serde_json::to_vec_pretty(catalog).map_err(persistence_error)?;
        bytes.push(b'\n');
        if bytes.len() as u64 > MAX_CATALOG_BYTES {
            return Err(catalog_size_error());
        }
        let parent = self
            .path
            .parent()
            .ok_or_else(|| AppError::Persistence("catalog path has no parent directory".into()))?;
        fs::create_dir_all(parent).map_err(persistence_error)?;
        // A complete temporary file beside the catalog, renamed over it: a
        // failed save leaves the previous catalog as it was.
        publish(&self.path, &bytes, Placement::Replace, None).map_err(AppError::Persistence)
    }
}

fn catalog_size_error() -> AppError {
    AppError::Persistence("Catalog exceeds the 32 MiB safety limit. Existing data was preserved; keep a backup and reduce the catalog before retrying.".into())
}

fn persistence_error(error: impl std::fmt::Display) -> AppError {
    AppError::Persistence(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_default_catalog() {
        let directory = tempfile::tempdir().unwrap();
        let repository = JsonCatalogRepository::new(directory.path().join("catalog.json"));
        // What the directory holds: a temporary file left beside the catalog
        // would be listed here, whatever its name.
        let files = || -> Vec<_> {
            fs::read_dir(directory.path())
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect()
        };

        repository.save(&Catalog::default()).unwrap();
        assert_eq!(repository.load().unwrap(), Catalog::default());
        assert_eq!(files(), ["catalog.json"]);
        // The file is the pretty-printed catalog and one final newline, and a
        // second save replaces it without leaving anything beside it.
        let expected = [
            serde_json::to_vec_pretty(&Catalog::default()).unwrap(),
            b"\n".to_vec(),
        ]
        .concat();
        assert_eq!(fs::read(repository.path()).unwrap(), expected);
        repository.save(&Catalog::default()).unwrap();
        assert_eq!(fs::read(repository.path()).unwrap(), expected);
        assert_eq!(files(), ["catalog.json"]);
    }

    #[test]
    fn invalid_and_oversized_catalogs_are_preserved_instead_of_becoming_empty() {
        let directory = tempfile::tempdir().unwrap();
        let repository = JsonCatalogRepository::new(directory.path().join("catalog.json"));
        assert_eq!(repository.load().unwrap(), Catalog::default());
        assert!(!repository.path().exists());
        fs::write(repository.path(), "not JSON").unwrap();
        assert!(repository.load().is_err());
        assert_eq!(fs::read_to_string(repository.path()).unwrap(), "not JSON");
        fs::File::create(repository.path())
            .unwrap()
            .set_len(MAX_CATALOG_BYTES + 1)
            .unwrap();
        assert!(repository
            .load()
            .unwrap_err()
            .to_string()
            .contains("32 MiB"));
        assert_eq!(
            fs::metadata(repository.path()).unwrap().len(),
            MAX_CATALOG_BYTES + 1
        );
    }

    #[test]
    fn failed_replacement_preserves_existing_directory_and_cleans_temporary_file() {
        let directory = tempfile::tempdir().unwrap();
        let repository = JsonCatalogRepository::new(directory.path().join("catalog.json"));
        fs::create_dir(repository.path()).unwrap();
        assert!(repository.load().is_err());
        assert!(repository.save(&Catalog::default()).is_err());
        assert!(repository.path().is_dir());
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn dangling_catalog_link_is_not_treated_as_a_new_library() {
        let directory = tempfile::tempdir().unwrap();
        let repository = JsonCatalogRepository::new(directory.path().join("catalog.json"));
        let target = directory.path().join("missing.json");
        std::os::unix::fs::symlink(&target, repository.path()).unwrap();
        assert!(repository.load().is_err());
        assert_eq!(fs::read_link(repository.path()).unwrap(), target);
    }
}
