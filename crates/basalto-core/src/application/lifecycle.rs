use std::sync::{Mutex, MutexGuard, TryLockError};

use crate::error::AppError;

/// Lets one Basalto operation run at a time. Share ONE instance across the
/// services that use the same catalog and managed data. The lock covers
/// Basalto operations, not the lifetime of launched processes.
#[derive(Default)]
pub struct ApplicationLifecycle {
    operation: Mutex<()>,
}

impl ApplicationLifecycle {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts an operation, or reports a conflict when another one is running.
    /// It never waits.
    pub(crate) fn begin(&self) -> Result<OperationGuard<'_>, AppError> {
        let guard = self.operation.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => AppError::Conflict(
                "another catalog, backend or launch operation is in progress; wait for it to finish and retry".into()),
            TryLockError::Poisoned(_) => AppError::Conflict(
                "an earlier operation was interrupted unexpectedly; restart Basalto before retrying".into()),
        })?;
        Ok(OperationGuard { _guard: guard })
    }
}

/// Held by a service method for the whole operation; dropping it lets the next
/// operation begin. It only excludes other operations: nothing is rolled back
/// when an operation fails. A helper that runs inside an operation does not
/// lock again; its caller holds the guard.
pub(crate) struct OperationGuard<'a> {
    _guard: MutexGuard<'a, ()>,
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn overlapping_threads_receive_a_retryable_conflict_and_can_retry() {
        let lifecycle = Arc::new(ApplicationLifecycle::default());
        let guard = lifecycle.begin().unwrap();
        let contender = lifecycle.clone();
        let result = std::thread::spawn(move || {
            matches!(contender.begin(), Err(AppError::Conflict(message)) if message.contains("in progress"))
        }).join().unwrap();
        assert!(result);
        drop(guard);
        assert!(lifecycle.begin().is_ok());
    }

    #[test]
    fn panic_poisoning_does_not_silently_resume_mutations() {
        let lifecycle = Arc::new(ApplicationLifecycle::default());
        let worker = lifecycle.clone();
        let _ = std::thread::spawn(move || {
            let _guard = worker.begin().unwrap();
            panic!("injected operation panic");
        })
        .join();
        assert!(
            matches!(lifecycle.begin(), Err(AppError::Conflict(message)) if message.contains("restart"))
        );
    }
}
