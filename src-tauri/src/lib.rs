//! Basalto's desktop shell: the composition root and the IPC commands. It
//! contains no `unsafe` code, and the compiler enforces that.
#![forbid(unsafe_code)]

mod commands;

use std::sync::Arc;

use basalto_core::{
    application::{
        ApplicationLifecycle, BackendRegistry, CatalogService, ManagedBackendService,
        PostProcessingService, PreviewService, StarterContentService,
    },
    backends::{built_in_backends, native_preview_backend},
    infrastructure::{
        detect_system_context, EmbeddedStarterLibrary, JsonCatalogRepository, LocalExecutionEngine,
        LocalShaderLibrary, ManagedVkBasaltStore, NativePreviewRuntime,
    },
};
use tauri::Manager;

pub struct AppState {
    preview: Arc<PreviewService>,
    catalog: Arc<CatalogService>,
    post_processing: Arc<PostProcessingService>,
    managed_backend: Arc<ManagedBackendService>,
    starter_content: Arc<StarterContentService>,
    _instance_lock: std::fs::File,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let application_data_directory = app.path().app_data_dir()?;
            std::fs::create_dir_all(&application_data_directory)?;
            let instance_lock =
                acquire_instance_lock(&application_data_directory.join("basalto.instance.lock"))?;
            let repository = Arc::new(JsonCatalogRepository::new(
                application_data_directory.join("catalog.json"),
            ));
            let context = detect_system_context(application_data_directory);
            let lifecycle = Arc::new(ApplicationLifecycle::new());
            let registry = Arc::new(BackendRegistry::new(built_in_backends()));
            // The one backend the preview bench is qualified for, given to both
            // the service that plans a preview and the runtime that runs it.
            let preview_backend = native_preview_backend();
            let managed_output_roots = registry.managed_output_roots(&context);
            let execution_engine = Arc::new(LocalExecutionEngine::new(
                managed_output_roots.clone(),
                context
                    .application_data_directory
                    .join("logs")
                    .join("launches"),
            ));
            let shader_library = Arc::new(LocalShaderLibrary::new(
                context
                    .application_data_directory
                    .join("library")
                    .join("shaders"),
            ));
            // The included effects, shared by the service that registers them
            // and the one that previews them.
            let starter_library = Arc::new(EmbeddedStarterLibrary::new(
                &context.application_data_directory,
            ));
            let state = AppState {
                preview: Arc::new(PreviewService::new(
                    repository.clone(),
                    registry.clone(),
                    context.clone(),
                    lifecycle.clone(),
                    Arc::new(NativePreviewRuntime::new(
                        context.clone(),
                        managed_output_roots,
                        preview_backend.clone(),
                    )),
                    starter_library.clone(),
                    preview_backend,
                )),
                managed_backend: Arc::new(ManagedBackendService::new(
                    ManagedVkBasaltStore::new(&context.application_data_directory),
                    lifecycle.clone(),
                )),
                starter_content: Arc::new(StarterContentService::new(
                    repository.clone(),
                    starter_library,
                    lifecycle.clone(),
                )),
                catalog: Arc::new(CatalogService::new(
                    repository.clone(),
                    shader_library,
                    lifecycle.clone(),
                )),
                post_processing: Arc::new(PostProcessingService::new(
                    repository,
                    registry,
                    context,
                    execution_engine,
                    lifecycle,
                )),
                _instance_lock: instance_lock,
            };
            // Included effects are always in the library. A conflicting or
            // unreadable catalog is reported by the UI later; startup goes on.
            if let Err(error) = state.starter_content.add(None) {
                eprintln!("Basalto: included effects were not registered: {error}");
            }
            // The included vkBasalt build is on unless the user turned it off. A
            // failed host check leaves it off, and its reason goes to standard
            // error only: the backend panel then shows "Not enabled", and shows
            // the reason when the user presses Enable, which repeats the check.
            if let Err(error) = state.managed_backend.enable_by_default() {
                eprintln!("Basalto: the included vkBasalt build was not enabled: {error}");
            }
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_preview_readiness,
            commands::get_preview_status,
            commands::start_preview,
            commands::stop_preview,
            commands::get_preview_image,
            commands::get_catalog,
            commands::save_game,
            commands::save_shader,
            commands::import_shader,
            commands::save_preset,
            commands::delete_game,
            commands::delete_shader,
            commands::set_shader_hidden,
            commands::delete_preset,
            commands::list_backends,
            commands::evaluate_compatibility,
            commands::prepare_preset,
            commands::apply_preset,
            commands::apply_preset_live,
            commands::apply_game_live,
            commands::apply_preset_draft_live,
            commands::launch_status,
            commands::in_game_changes,
            commands::discard_in_game_changes,
            commands::add_starter_content,
            commands::get_managed_backend,
            commands::enable_managed_backend,
            commands::disable_managed_backend,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Basalto")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(state) = app.try_state::<AppState>() {
                    state.preview.shutdown();
                }
            }
        });
}

/// Takes the exclusive advisory lock that keeps two Basalto instances from
/// using one catalog. It never waits: a lock held elsewhere is an error.
fn acquire_instance_lock(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::fs::{OpenOptions, TryLockError};

    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(path)?;
    // The file remains owned by AppState, so the advisory lock is released by the
    // operating system even if the process exits without a graceful shutdown.
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "another Basalto instance is already using this catalog",
        )),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_lock_rejects_overlap_and_is_released_on_close() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "basalto-instance-lock-{}-{unique}",
            std::process::id()
        ));

        let first = acquire_instance_lock(&path).unwrap();
        let error = acquire_instance_lock(&path).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(
            error.to_string(),
            "another Basalto instance is already using this catalog"
        );

        drop(first);
        let second = acquire_instance_lock(&path).unwrap();
        drop(second);
        std::fs::remove_file(path).unwrap();
    }
}
