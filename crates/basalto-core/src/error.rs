use serde::Serialize;
use thiserror::Error;

use crate::domain::{BackendId, GameId, PresetId, ShaderId};

#[derive(Debug, Error)]
pub enum AppError {
    #[error("validation failed: {0}")]
    Validation(String),
    #[error("operation conflicts with existing data: {0}")]
    Conflict(String),
    #[error("game {0} was not found")]
    GameNotFound(GameId),
    #[error("shader {0} was not found")]
    ShaderNotFound(ShaderId),
    #[error("preset {0} was not found")]
    PresetNotFound(PresetId),
    #[error("backend {0} was not found")]
    BackendNotFound(BackendId),
    #[error("backend {0} is unavailable: {1}")]
    BackendUnavailable(BackendId, String),
    #[error("no compatible post-processing backend is available")]
    NoCompatibleBackend,
    /// The message names the backend and its blocking compatibility issues.
    #[error("{1}")]
    Incompatible(BackendId, String),
    #[error("persistence failed: {0}")]
    Persistence(String),
    #[error("backend failed: {0}")]
    Backend(String),
    #[error("partial compatibility must be explicitly accepted before launch")]
    PartialConfirmationRequired,
    /// Launching would overwrite changes made in the game that were never saved.
    #[error("{0} has changes made in the game: save or discard them before launching")]
    InGameChangesPending(String),
    #[error("execution failed: {0}")]
    Execution(String),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppErrorDto {
    pub code: &'static str,
    pub message: String,
}

impl From<AppError> for AppErrorDto {
    fn from(error: AppError) -> Self {
        let code = match &error {
            AppError::Validation(_) => "validation",
            AppError::Conflict(_) => "conflict",
            AppError::GameNotFound(_) => "game_not_found",
            AppError::ShaderNotFound(_) => "shader_not_found",
            AppError::PresetNotFound(_) => "preset_not_found",
            AppError::BackendNotFound(_) => "backend_not_found",
            AppError::BackendUnavailable(_, _) => "backend_unavailable",
            AppError::NoCompatibleBackend => "no_compatible_backend",
            AppError::Incompatible(..) => "incompatible",
            AppError::Persistence(_) => "persistence",
            AppError::Backend(_) => "backend",
            AppError::PartialConfirmationRequired => "partial_confirmation_required",
            AppError::InGameChangesPending(_) => "in_game_changes_pending",
            AppError::Execution(_) => "execution",
        };

        Self {
            code,
            message: error.to_string(),
        }
    }
}
