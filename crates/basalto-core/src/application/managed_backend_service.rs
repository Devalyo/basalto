use super::ApplicationLifecycle;
use crate::{domain::ManagedBackendStatus, error::AppError, infrastructure::ManagedVkBasaltStore};
use std::sync::Arc;

pub struct ManagedBackendService {
    store: ManagedVkBasaltStore,
    lifecycle: Arc<ApplicationLifecycle>,
}

impl ManagedBackendService {
    pub fn new(store: ManagedVkBasaltStore, lifecycle: Arc<ApplicationLifecycle>) -> Self {
        Self { store, lifecycle }
    }
    pub fn status(&self) -> Result<ManagedBackendStatus, AppError> {
        let _guard = self.lifecycle.begin()?;
        Ok(self.store.inspect())
    }
    pub fn enable(&self, revision: &str) -> Result<ManagedBackendStatus, AppError> {
        let _guard = self.lifecycle.begin()?;
        self.store.enable(revision).map_err(AppError::Backend)?;
        Ok(self.store.inspect())
    }
    /// Startup: turns the included build on unless the user turned it off.
    pub fn enable_by_default(&self) -> Result<bool, AppError> {
        let _guard = self.lifecycle.begin()?;
        self.store.enable_by_default().map_err(AppError::Backend)
    }
    pub fn disable(&self) -> Result<ManagedBackendStatus, AppError> {
        let _guard = self.lifecycle.begin()?;
        self.store.disable().map_err(AppError::Backend)?;
        Ok(self.store.inspect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn management_shares_the_catalog_lifecycle_guard() {
        let dir = tempfile::tempdir().unwrap();
        let lifecycle = Arc::new(ApplicationLifecycle::default());
        let service =
            ManagedBackendService::new(ManagedVkBasaltStore::new(dir.path()), lifecycle.clone());
        let guard = lifecycle.begin().unwrap();
        assert!(matches!(service.status(), Err(AppError::Conflict(_))));
        assert!(matches!(service.enable("any"), Err(AppError::Conflict(_))));
        assert!(matches!(service.disable(), Err(AppError::Conflict(_))));
        assert!(matches!(
            service.enable_by_default(),
            Err(AppError::Conflict(_))
        ));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        drop(guard);
        assert!(service.status().unwrap().can_enable);
    }
}
