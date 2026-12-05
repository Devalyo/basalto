use tauri::State;

use basalto_core::{
    application::{
        ApplyRequest, ApplyResult, EvaluateRequest, ImportShaderRequest, InGameChanges,
        LiveUpdateResult, PreparationResult, PrepareRequest,
    },
    domain::{
        BackendDescriptor, Catalog, CompatibilityResult, Game, GameId, LaunchStatus,
        ManagedBackendStatus, Preset, PresetId, PreviewImage, PreviewReadiness, PreviewRequest,
        PreviewStatus, Shader, ShaderId,
    },
    error::{AppError, AppErrorDto},
};

use crate::AppState;

#[tauri::command]
pub async fn get_preview_readiness(
    state: State<'_, AppState>,
) -> Result<PreviewReadiness, AppErrorDto> {
    let service = state.preview.clone();
    blocking(move || service.readiness()).await
}
#[tauri::command]
pub async fn get_preview_status(
    state: State<'_, AppState>,
) -> Result<Option<PreviewStatus>, AppErrorDto> {
    let service = state.preview.clone();
    blocking(move || service.status()).await
}
#[tauri::command]
pub async fn start_preview(
    state: State<'_, AppState>,
    request: PreviewRequest,
) -> Result<PreviewStatus, AppErrorDto> {
    let service = state.preview.clone();
    blocking(move || service.start(request)).await
}
#[tauri::command]
pub async fn stop_preview(state: State<'_, AppState>, id: String) -> Result<(), AppErrorDto> {
    let service = state.preview.clone();
    blocking(move || service.stop(preview_id(&id)?)).await
}
#[tauri::command]
pub async fn get_preview_image(
    state: State<'_, AppState>,
    id: String,
    image: PreviewImage,
) -> Result<String, AppErrorDto> {
    let service = state.preview.clone();
    blocking(move || service.image(preview_id(&id)?, image)).await
}

/// The preview session id the frontend sends as text, as the id type the
/// preview service takes (inferred where it is used).
fn preview_id<Id: std::str::FromStr>(text: &str) -> Result<Id, AppError> {
    text.parse()
        .map_err(|_| AppError::Validation("Invalid preview ID".into()))
}

/// Runs a service call on the blocking thread pool, so no command holds up the
/// interface, and converts its error into the form the frontend receives.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppErrorDto> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| AppErrorDto {
            code: "execution",
            message: format!("Backend task failed: {error}"),
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_managed_backend(
    state: State<'_, AppState>,
) -> Result<ManagedBackendStatus, AppErrorDto> {
    let service = state.managed_backend.clone();
    blocking(move || service.status()).await
}

#[tauri::command]
pub async fn enable_managed_backend(
    state: State<'_, AppState>,
    revision: String,
) -> Result<ManagedBackendStatus, AppErrorDto> {
    let service = state.managed_backend.clone();
    blocking(move || service.enable(&revision)).await
}

#[tauri::command]
pub async fn disable_managed_backend(
    state: State<'_, AppState>,
) -> Result<ManagedBackendStatus, AppErrorDto> {
    let service = state.managed_backend.clone();
    blocking(move || service.disable()).await
}

#[tauri::command]
pub async fn add_starter_content(
    state: State<'_, AppState>,
    template_id: Option<String>,
) -> Result<Catalog, AppErrorDto> {
    let service = state.starter_content.clone();
    blocking(move || service.add(template_id.as_deref())).await
}

#[tauri::command]
pub async fn get_catalog(state: State<'_, AppState>) -> Result<Catalog, AppErrorDto> {
    let service = state.catalog.clone();
    blocking(move || service.catalog()).await
}

#[tauri::command]
pub async fn save_game(state: State<'_, AppState>, game: Game) -> Result<Catalog, AppErrorDto> {
    let service = state.catalog.clone();
    blocking(move || service.save_game(game)).await
}

#[tauri::command]
pub async fn save_shader(
    state: State<'_, AppState>,
    shader: Shader,
) -> Result<Catalog, AppErrorDto> {
    let service = state.catalog.clone();
    blocking(move || service.save_shader(shader)).await
}

#[tauri::command]
pub async fn import_shader(
    state: State<'_, AppState>,
    request: ImportShaderRequest,
) -> Result<Catalog, AppErrorDto> {
    let service = state.catalog.clone();
    blocking(move || service.import_shader(request)).await
}

#[tauri::command]
pub async fn save_preset(
    state: State<'_, AppState>,
    preset: Preset,
) -> Result<Catalog, AppErrorDto> {
    let service = state.catalog.clone();
    blocking(move || service.save_preset(preset)).await
}

#[tauri::command]
pub async fn delete_game(state: State<'_, AppState>, id: GameId) -> Result<Catalog, AppErrorDto> {
    let service = state.catalog.clone();
    blocking(move || service.delete_game(id)).await
}

#[tauri::command]
pub async fn delete_shader(
    state: State<'_, AppState>,
    id: ShaderId,
) -> Result<Catalog, AppErrorDto> {
    let service = state.catalog.clone();
    blocking(move || service.delete_shader(id)).await
}

#[tauri::command]
pub async fn set_shader_hidden(
    state: State<'_, AppState>,
    id: ShaderId,
    hidden: bool,
) -> Result<Catalog, AppErrorDto> {
    let service = state.catalog.clone();
    blocking(move || service.set_shader_hidden(id, hidden)).await
}

#[tauri::command]
pub async fn delete_preset(
    state: State<'_, AppState>,
    id: PresetId,
) -> Result<Catalog, AppErrorDto> {
    let service = state.catalog.clone();
    blocking(move || service.delete_preset(id)).await
}

#[tauri::command]
pub async fn list_backends(
    state: State<'_, AppState>,
) -> Result<Vec<BackendDescriptor>, AppErrorDto> {
    let service = state.post_processing.clone();
    blocking(move || Ok(service.backends())).await
}

#[tauri::command]
pub async fn evaluate_compatibility(
    state: State<'_, AppState>,
    request: EvaluateRequest,
) -> Result<CompatibilityResult, AppErrorDto> {
    let service = state.post_processing.clone();
    blocking(move || service.evaluate(request)).await
}

#[tauri::command]
pub async fn prepare_preset(
    state: State<'_, AppState>,
    request: PrepareRequest,
) -> Result<PreparationResult, AppErrorDto> {
    let service = state.post_processing.clone();
    blocking(move || service.prepare(request)).await
}

#[tauri::command]
pub async fn apply_preset(
    state: State<'_, AppState>,
    request: ApplyRequest,
) -> Result<ApplyResult, AppErrorDto> {
    let service = state.post_processing.clone();
    blocking(move || service.apply(request)).await
}

#[tauri::command]
pub fn launch_status(state: State<'_, AppState>, process_id: u32) -> LaunchStatus {
    state.post_processing.launch_status(process_id)
}

#[tauri::command]
pub async fn in_game_changes(
    state: State<'_, AppState>,
    game_id: GameId,
) -> Result<Option<InGameChanges>, AppErrorDto> {
    let service = state.post_processing.clone();
    blocking(move || service.in_game_changes(game_id)).await
}

#[tauri::command]
pub async fn discard_in_game_changes(
    state: State<'_, AppState>,
    game_id: GameId,
) -> Result<(), AppErrorDto> {
    let service = state.post_processing.clone();
    blocking(move || service.discard_in_game_changes(game_id)).await
}

#[tauri::command]
pub async fn apply_preset_draft_live(
    state: State<'_, AppState>,
    preset: Preset,
) -> Result<LiveUpdateResult, AppErrorDto> {
    let service = state.post_processing.clone();
    blocking(move || service.apply_preset_draft_live(preset)).await
}

#[tauri::command]
pub async fn apply_game_live(
    state: State<'_, AppState>,
    game_id: GameId,
) -> Result<LiveUpdateResult, AppErrorDto> {
    let service = state.post_processing.clone();
    blocking(move || service.apply_game_live(game_id)).await
}

#[tauri::command]
pub async fn apply_preset_live(
    state: State<'_, AppState>,
    preset_id: PresetId,
) -> Result<LiveUpdateResult, AppErrorDto> {
    let service = state.post_processing.clone();
    blocking(move || service.apply_live(preset_id)).await
}
