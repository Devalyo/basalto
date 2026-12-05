//! The preview: one fixed scene rendered without and with a preset through the
//! real backend, in an isolated session whose evidence is kept. A run happens
//! on a worker thread; the game catalog is never changed.
use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::JoinHandle,
};

use super::{
    ApplicationLifecycle, BackendRegistry, CatalogRepository, PreviewRuntime, StarterLibrary,
};
use crate::{
    domain::{
        BackendAvailability, BackendId, CompatibilityLevel, Game, PreparedExecution, Preset,
        PreviewImage, PreviewPhase, PreviewPresentation, PreviewPreset, PreviewProgress,
        PreviewReadiness, PreviewRequest, PreviewScene, PreviewStatus, Shader, SystemContext,
    },
    error::AppError,
    infrastructure::starter_pack,
};

pub struct PreviewService {
    repository: Arc<dyn CatalogRepository>,
    registry: Arc<BackendRegistry>,
    context: SystemContext,
    lifecycle: Arc<ApplicationLifecycle>,
    runtime: Arc<dyn PreviewRuntime>,
    library: Arc<dyn StarterLibrary>,
    backend: BackendId,
    state: Arc<Mutex<Option<PreviewStatus>>>,
    worker: Mutex<Option<Worker>>,
}

/// The thread of the current or the last preview, and the flag that stops it.
struct Worker {
    id: uuid::Uuid,
    cancel: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

/// One preview run. It owns the request and its clones of the service's
/// handles, so the worker thread borrows nothing from the service.
struct Session {
    id: uuid::Uuid,
    request: PreviewRequest,
    cancel: Arc<AtomicBool>,
    state: Arc<Mutex<Option<PreviewStatus>>>,
    repository: Arc<dyn CatalogRepository>,
    registry: Arc<BackendRegistry>,
    context: SystemContext,
    lifecycle: Arc<ApplicationLifecycle>,
    runtime: Arc<dyn PreviewRuntime>,
    library: Arc<dyn StarterLibrary>,
    backend: BackendId,
}

impl PreviewService {
    /// `library` holds the included effects a starter preset is previewed
    /// with; the composition root passes the instance it gives
    /// `StarterContentService`. `backend` is the adapter the bench is qualified
    /// against; the composition root passes `backends::native_preview_backend()`.
    pub fn new(
        repository: Arc<dyn CatalogRepository>,
        registry: Arc<BackendRegistry>,
        context: SystemContext,
        lifecycle: Arc<ApplicationLifecycle>,
        runtime: Arc<dyn PreviewRuntime>,
        library: Arc<dyn StarterLibrary>,
        backend: BackendId,
    ) -> Self {
        Self {
            repository,
            registry,
            context,
            lifecycle,
            runtime,
            library,
            backend,
            state: Arc::new(Mutex::new(None)),
            worker: Mutex::new(None),
        }
    }

    pub fn readiness(&self) -> Result<PreviewReadiness, AppError> {
        let _guard = self.lifecycle.begin()?;
        let mut missing = self.runtime.missing();
        let mut window_missing = self.runtime.window_missing();
        let backend = self
            .registry
            .backend(&self.backend)
            .ok_or_else(|| AppError::BackendNotFound(self.backend.clone()))?;
        let detection = backend.detection(&self.context);
        if let BackendAvailability::Unavailable { reason } = &detection.availability {
            // Neither presentation runs without the backend.
            let unavailable = format!(
                "{}: {reason}. Open Backends to check or enable it.",
                backend.name()
            );
            window_missing.push(unavailable.clone());
            missing.push(unavailable);
        }
        let source = detection
            .detected_path
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "not detected".into());
        Ok(PreviewReadiness {
            window_missing,
            included_tool: self.runtime.tool_info(),
            scenes: self.runtime.scenes(),
            missing,
            backend_id: self.backend.clone(),
            backend_description: format!(
                "{} — {source}. Native test only; no game, compatibility-layer or performance certification.",
                backend.name()
            ),
        })
    }

    pub fn status(&self) -> Result<Option<PreviewStatus>, AppError> {
        self.state
            .lock()
            .map(|state| state.clone())
            .map_err(|_| conflict("Preview status lock failed"))
    }

    /// Starts a preview on a worker thread and returns its initial status;
    /// `status` follows the run. One preview runs at a time.
    pub fn start(&self, request: PreviewRequest) -> Result<PreviewStatus, AppError> {
        let mut worker = self
            .worker
            .lock()
            .map_err(|_| conflict("Preview control lock failed"))?;
        if worker
            .as_ref()
            .is_some_and(|worker| !worker.thread.is_finished())
        {
            return Err(conflict(
                "A preview is already active; stop it or wait for completion.",
            ));
        }
        if let Some(finished) = worker.take() {
            let _ = finished.thread.join();
        }
        self.preflight(&request)?;

        let id = uuid::Uuid::new_v4();
        let initial = PreviewStatus {
            presentation: request.presentation,
            id,
            phase: PreviewPhase::Preparing,
            scene: request.scene,
            preset_name: "Preparing selected preset".into(),
            backend_id: self.backend.clone(),
            evidence_directory: self.runtime.session_directory(id),
            message: "Preparing an isolated test; your game catalog will not be changed.".into(),
            baseline_ready: false,
            applied_ready: false,
            baseline_frame: 0,
            applied_frame: 0,
            diagnostics: String::new(),
        };
        *self
            .state
            .lock()
            .map_err(|_| conflict("Preview status lock failed"))? = Some(initial.clone());

        let cancel = Arc::new(AtomicBool::new(false));
        let session = Session {
            id,
            request,
            cancel: cancel.clone(),
            state: self.state.clone(),
            repository: self.repository.clone(),
            registry: self.registry.clone(),
            context: self.context.clone(),
            lifecycle: self.lifecycle.clone(),
            runtime: self.runtime.clone(),
            library: self.library.clone(),
            backend: self.backend.clone(),
        };
        let thread = std::thread::Builder::new()
            .name(format!("basalto-preview-{id}"))
            .spawn(move || session.run())
            .map_err(|error| {
                update_status(&self.state, |status| {
                    status.phase = PreviewPhase::Failed;
                    status.message = error.to_string();
                });
                AppError::Execution(error.to_string())
            })?;
        *worker = Some(Worker { id, cancel, thread });
        Ok(initial)
    }

    /// Refuses a request that cannot run, before a session exists: nothing is
    /// started and no evidence is written.
    fn preflight(&self, request: &PreviewRequest) -> Result<(), AppError> {
        let readiness = self.readiness()?;
        let missing = match request.presentation {
            PreviewPresentation::NativeWindow => &readiness.window_missing,
            PreviewPresentation::Captured => &readiness.missing,
        };
        if !missing.is_empty() {
            return Err(AppError::Validation(missing.join("\n")));
        }
        if request.presentation == PreviewPresentation::NativeWindow
            && request.scene == PreviewScene::Cube
        {
            return Err(AppError::Validation(
                "Choose an included scene for the native window, or captured mode for vkcube."
                    .into(),
            ));
        }
        if !readiness
            .scenes
            .iter()
            .any(|scene| scene.id == request.scene && scene.program.is_some())
        {
            return Err(AppError::Validation(
                "Selected scene tool is unavailable; choose an installed scene.".into(),
            ));
        }
        Ok(())
    }

    pub fn stop(&self, id: uuid::Uuid) -> Result<(), AppError> {
        let worker = self
            .worker
            .lock()
            .map_err(|_| conflict("Preview control lock failed"))?;
        match worker.as_ref() {
            Some(worker) if worker.id == id => {
                worker.cancel.store(true, Ordering::Release);
                Ok(())
            }
            _ => Err(conflict("That preview is no longer the current session.")),
        }
    }

    pub fn image(&self, id: uuid::Uuid, image: PreviewImage) -> Result<String, AppError> {
        let state = self
            .status()?
            .ok_or_else(|| conflict("No preview session."))?;
        if state.id != id {
            return Err(conflict("That preview is no longer the current session."));
        }
        if state.presentation == PreviewPresentation::NativeWindow {
            return Err(AppError::Validation(
                "Native-window previews do not capture images. Use captured mode for retained frames."
                    .into(),
            ));
        }
        self.runtime.image(id, image).map_err(AppError::Execution)
    }

    /// Stops the current preview, if any, and waits for its thread.
    pub fn shutdown(&self) {
        if let Ok(mut worker) = self.worker.lock() {
            if let Some(worker) = worker.take() {
                worker.cancel.store(true, Ordering::Release);
                let _ = worker.thread.join();
            }
        }
    }
}

impl Drop for PreviewService {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl Session {
    /// The whole run, on the worker thread. A panic inside it is reported as a
    /// failed preview, like any other error.
    fn run(self) {
        let result = catch_unwind(AssertUnwindSafe(|| self.run_session())).unwrap_or_else(|_| {
            Err(AppError::Execution(
                "Preview worker failed unexpectedly; retained evidence was not deleted.".into(),
            ))
        });
        self.finish(result);
    }

    /// Selects the preset, creates the session, plans the launch and runs the
    /// scene. `Ok` carries the runtime's closing message.
    fn run_session(&self) -> Result<String, AppError> {
        // Hold through the bounded run: imported sources/backend selection
        // cannot be removed by another Basalto operation between frames.
        let _guard = self.lifecycle.begin()?;
        let (preset, shaders) = self.select_preset()?;
        if self.cancel.load(Ordering::Acquire) {
            return Err(AppError::Execution("Preview stopped before launch.".into()));
        }
        let root = self
            .runtime
            .create_session(self.id)
            .map_err(AppError::Execution)?;
        let game = self
            .runtime
            .game(self.request.scene, self.id, &root)
            .map_err(AppError::Execution)?;
        let execution = self.plan(&game, &preset, &shaders)?;
        update_status(&self.state, |status| {
            status.preset_name = preset.name.clone()
        });
        let report = |progress| self.report(progress);
        match self.request.presentation {
            PreviewPresentation::Captured => {
                self.runtime.run(&execution, &root, &self.cancel, &report)
            }
            PreviewPresentation::NativeWindow => self.runtime.run_window(
                &execution,
                &root,
                &format!("{} · {}", game.name, preset.name),
                &self.cancel,
                &report,
            ),
        }
        .map_err(AppError::Execution)
    }

    /// The preset to preview and the shaders it may use: a new preset from an
    /// included template with the included effects, or a saved preset with the
    /// catalog's shaders.
    fn select_preset(&self) -> Result<(Preset, Vec<Shader>), AppError> {
        match &self.request.preset {
            PreviewPreset::Starter(template) => {
                let preset = starter_pack()
                    .preset_from_template(template)
                    .map_err(AppError::Validation)?;
                self.library.materialize().map_err(AppError::Persistence)?;
                Ok((preset, self.library.shaders()))
            }
            PreviewPreset::Saved(id) => {
                let catalog = self.repository.load()?;
                let preset = catalog
                    .preset(*id)
                    .ok_or(AppError::PresetNotFound(*id))?
                    .clone();
                Ok((preset, catalog.shaders))
            }
        }
    }

    /// The launch plan for the scene. Stricter than a launch, which accepts
    /// warnings: a preview needs the preset fully supported.
    fn plan(
        &self,
        game: &Game,
        preset: &Preset,
        shaders: &[Shader],
    ) -> Result<PreparedExecution, AppError> {
        let compatibility =
            self.registry
                .evaluate(&self.context, &self.backend, game, preset, shaders)?;
        if compatibility.level != CompatibilityLevel::Supported {
            let issues: Vec<_> = compatibility
                .issues
                .iter()
                .map(|issue| issue.message.as_str())
                .collect();
            return Err(AppError::Validation(format!(
                "Preview requires full compatibility: {}",
                issues.join("; ")
            )));
        }
        // Compatibility was evaluated once, above, and found no issue, so the
        // registry's resolution, which would evaluate again, is not used. What
        // it would add is the check that the backend is still available.
        let backend = self
            .registry
            .backend(&self.backend)
            .ok_or_else(|| AppError::BackendNotFound(self.backend.clone()))?;
        if let BackendAvailability::Unavailable { reason } =
            backend.detection(&self.context).availability
        {
            return Err(AppError::BackendUnavailable(self.backend.clone(), reason));
        }
        backend
            .prepare(&self.context, game, preset, shaders)
            .map_err(AppError::Backend)
    }

    /// Shows the runtime's progress in the status.
    fn report(&self, progress: PreviewProgress) {
        let message = match progress.phase {
            PreviewPhase::Baseline => "Rendering the original scene…",
            PreviewPhase::Applied => "Rendering the selected preset through the real backend…",
            PreviewPhase::Live
                if self.request.presentation == PreviewPresentation::NativeWindow =>
            {
                "Live in the comparison window — direct Vulkan rendering for up to 60 seconds. Stop here, press Escape, or close that window."
            }
            PreviewPhase::Live => {
                "Live native comparison — sampled frames for 20 seconds. Stop at any time."
            }
            _ => "Preparing…",
        };
        update_status(&self.state, |status| {
            status.phase = progress.phase;
            status.baseline_frame = progress.baseline_frame;
            status.applied_frame = progress.applied_frame;
            status.baseline_ready = progress.baseline_frame > 0;
            status.applied_ready = progress.applied_frame > 0;
            status.message = message.into();
        });
    }

    /// Writes how the run ended into the status and has the runtime keep that
    /// status with the session's evidence.
    fn finish(&self, result: Result<String, AppError>) {
        let diagnostics = self.runtime.diagnostics(self.id);
        let captured = self.request.presentation == PreviewPresentation::Captured;
        update_status(&self.state, |status| {
            let cancelled = self.cancel.load(Ordering::Acquire);
            status.phase = if cancelled {
                PreviewPhase::Cancelled
            } else if result.is_ok() {
                PreviewPhase::Complete
            } else {
                PreviewPhase::Failed
            };
            status.message = if cancelled {
                "Stopped. Owned test processes have been reaped; any completed captures and logs are retained.".into()
            } else {
                result.unwrap_or_else(|error| error.to_string())
            };
            let has_image = |image| captured && self.runtime.image(self.id, image).is_ok();
            status.baseline_ready = has_image(PreviewImage::Baseline);
            status.applied_ready = has_image(PreviewImage::Applied);
            status.diagnostics = diagnostics;
            if let Err(error) = self.runtime.record_result(status) {
                status
                    .message
                    .push_str(&format!(" Result record could not be saved: {error}"));
            }
        });
    }
}

/// Changes the current status, when there is one. A poisoned lock is left
/// alone: `status` reports it.
fn update_status(state: &Mutex<Option<PreviewStatus>>, change: impl FnOnce(&mut PreviewStatus)) {
    if let Ok(mut state) = state.lock() {
        if let Some(status) = state.as_mut() {
            change(status);
        }
    }
}

fn conflict(message: &str) -> AppError {
    AppError::Conflict(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        backends::VkBasaltBackend,
        domain::{
            BackendCapabilities, Catalog, GameId, PostProcessingBackend, PresetId, PreviewSceneInfo,
        },
        infrastructure::{EmbeddedStarterLibrary, JsonCatalogRepository, NativePreviewRuntime},
        test_support::{
            context, effect, every_capability, wait_until, ContextBuilder, FakeBackend,
        },
    };
    use std::{
        path::{Path, PathBuf},
        sync::atomic::AtomicUsize,
        time::Duration,
    };
    struct TestRuntime {
        inner: NativePreviewRuntime,
        block: bool,
        fail: bool,
        calls: AtomicUsize,
        capture_missing: AtomicBool,
    }
    impl PreviewRuntime for TestRuntime {
        fn scenes(&self) -> Vec<PreviewSceneInfo> {
            [PreviewScene::Cube, PreviewScene::Texture]
                .into_iter()
                .map(|id| PreviewSceneInfo {
                    id,
                    name: "Fixture".into(),
                    description: "Not a render test".into(),
                    tool: "fixture".into(),
                    program: Some("/bin/true".into()),
                })
                .collect()
        }
        fn missing(&self) -> Vec<String> {
            if self.capture_missing.load(Ordering::Acquire) {
                return vec!["fixture capture tools missing".into()];
            }
            vec![]
        }
        fn window_missing(&self) -> Vec<String> {
            vec![]
        }
        fn run_window(
            &self,
            _: &PreparedExecution,
            _: &Path,
            _: &str,
            cancel: &AtomicBool,
            progress: &dyn Fn(PreviewProgress),
        ) -> Result<String, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            progress(PreviewProgress {
                phase: PreviewPhase::Live,
                baseline_frame: 0,
                applied_frame: 0,
            });
            if self.block {
                while !cancel.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            Ok("fixture native window; not rendering proof".into())
        }
        fn session_directory(&self, id: uuid::Uuid) -> PathBuf {
            self.inner.session_directory(id)
        }
        fn create_session(&self, id: uuid::Uuid) -> Result<PathBuf, String> {
            self.inner.create_session(id)
        }
        fn game(&self, _: PreviewScene, id: uuid::Uuid, root: &Path) -> Result<Game, String> {
            Ok(crate::test_support::game("/bin/true")
                .id(GameId(id))
                .name("Fixture")
                .working_directory(root)
                .build())
        }
        fn run(
            &self,
            _: &PreparedExecution,
            _: &Path,
            cancel: &AtomicBool,
            progress: &dyn Fn(PreviewProgress),
        ) -> Result<String, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            progress(PreviewProgress {
                phase: PreviewPhase::Baseline,
                baseline_frame: 0,
                applied_frame: 0,
            });
            if self.block {
                while !cancel.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                return Err("cancelled fixture".into());
            }
            if self.fail {
                Err("fixture renderer failure".into())
            } else {
                progress(PreviewProgress {
                    phase: PreviewPhase::Live,
                    baseline_frame: 3,
                    applied_frame: 2,
                });
                Ok("fixture complete, not real rendering".into())
            }
        }
        fn image(&self, _: uuid::Uuid, _: PreviewImage) -> Result<String, String> {
            Err("no fixture image".into())
        }
        fn diagnostics(&self, _: uuid::Uuid) -> String {
            "fixture diagnostics".into()
        }
        fn record_result(&self, status: &PreviewStatus) -> Result<(), String> {
            self.inner.record_result(status)
        }
    }
    type Fixture = (
        tempfile::TempDir,
        PreviewService,
        Arc<ApplicationLifecycle>,
        Arc<TestRuntime>,
    );

    /// A service whose runtime renders nothing (`TestRuntime`) and whose
    /// backend is a fake: one that, like a mechanism outside the game,
    /// declares no access to depth data.
    fn fixture(block: bool, fail: bool) -> Fixture {
        let backend = FakeBackend::new("bench").capabilities(BackendCapabilities {
            depth_buffer: false,
            ..every_capability()
        });
        fixture_with(backend.boxed(), context(), block, fail)
    }

    /// The same service for `backend`, on the system `installed` describes.
    fn fixture_with(
        backend: Box<dyn PostProcessingBackend>,
        installed: ContextBuilder,
        block: bool,
        fail: bool,
    ) -> Fixture {
        let temp = tempfile::tempdir().unwrap();
        let context = installed.application_data(temp.path()).build();
        let backend_id = backend.id();
        let lifecycle = Arc::new(ApplicationLifecycle::default());
        let runtime = Arc::new(TestRuntime {
            inner: NativePreviewRuntime::new(context.clone(), vec![], backend_id.clone()),
            block,
            fail,
            calls: AtomicUsize::new(0),
            capture_missing: AtomicBool::new(false),
        });
        let repository = Arc::new(JsonCatalogRepository::new(temp.path().join("catalog.json")));
        repository.save(&Catalog::default()).unwrap();
        let service = PreviewService::new(
            repository,
            Arc::new(BackendRegistry::new(vec![backend])),
            context,
            lifecycle.clone(),
            runtime.clone(),
            Arc::new(EmbeddedStarterLibrary::new(temp.path())),
            backend_id,
        );
        (temp, service, lifecycle, runtime)
    }
    fn request() -> PreviewRequest {
        PreviewRequest {
            presentation: PreviewPresentation::Captured,
            scene: PreviewScene::Cube,
            preset: PreviewPreset::Starter("monochrome".into()),
        }
    }
    /// Waits for the current preview to end and returns its final status.
    fn finish(service: &PreviewService) -> PreviewStatus {
        let status = || service.status().unwrap().unwrap();
        wait_until("the preview to finish", || !status().phase.is_active());
        status()
    }
    /// Waits until the worker thread has asked the runtime to run the scene.
    fn wait_for_the_scene_to_run(runtime: &TestRuntime) {
        wait_until("the worker to start the scene", || {
            runtime.calls.load(Ordering::SeqCst) > 0
        });
    }
    /// The one test here with a real adapter: vkBasalt, found as a system
    /// install, evaluates and plans the included template. The runtime is
    /// still the fixture's, so nothing is rendered.
    #[test]
    fn with_the_real_vkbasalt_adapter_a_starter_preview_is_planned_without_changing_the_catalog() {
        let (temp, service, _, runtime) = fixture_with(
            Box::new(VkBasaltBackend),
            context().system_vkbasalt(),
            false,
            false,
        );
        let before = std::fs::read(temp.path().join("catalog.json")).unwrap();
        let started = service.start(request()).unwrap();
        let status = finish(&service);
        assert_eq!(status.phase, PreviewPhase::Complete);
        assert_eq!(status.preset_name, "Monochrome");
        assert_eq!((status.baseline_frame, status.applied_frame), (3, 2));
        assert_eq!(runtime.calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            before,
            std::fs::read(temp.path().join("catalog.json")).unwrap()
        );
        assert!(started.evidence_directory.join("result.json").is_file());
        assert!(!status.baseline_ready); // fake completion is not an image
        assert!(service
            .image(uuid::Uuid::new_v4(), PreviewImage::Baseline)
            .is_err());
    }
    #[test]
    fn duplicate_start_cancel_and_lifecycle_guard_remain_responsive() {
        let (_temp, service, lifecycle, runtime) = fixture(true, false);
        let started = service.start(request()).unwrap();
        wait_for_the_scene_to_run(&runtime);
        assert!(matches!(
            service.start(request()),
            Err(AppError::Conflict(_))
        ));
        assert!(lifecycle.begin().is_err());
        assert_eq!(
            service.status().unwrap().unwrap().phase,
            PreviewPhase::Baseline
        );
        assert!(service.stop(uuid::Uuid::new_v4()).is_err());
        service.stop(started.id).unwrap();
        assert_eq!(finish(&service).phase, PreviewPhase::Cancelled);
        service.shutdown();
        assert!(lifecycle.begin().is_ok());
    }
    #[test]
    fn shutdown_stops_and_joins_owned_worker() {
        let (_temp, service, _, _) = fixture(true, false);
        service.start(request()).unwrap();
        service.shutdown();
        assert_eq!(
            service.status().unwrap().unwrap().phase,
            PreviewPhase::Cancelled
        );
    }
    #[test]
    fn bad_preset_and_runtime_failure_are_not_success() {
        let (_temp, service, _, runtime) = fixture(false, true);
        service
            .start(PreviewRequest {
                preset: PreviewPreset::Starter("nonexistent".into()),
                ..request()
            })
            .unwrap();
        assert_eq!(finish(&service).phase, PreviewPhase::Failed);
        service.shutdown();
        assert_eq!(runtime.calls.load(Ordering::SeqCst), 0);
        service.start(request()).unwrap();
        let result = finish(&service);
        assert_eq!(result.phase, PreviewPhase::Failed);
        assert!(result.message.contains("fixture renderer failure"));
        assert!(result.diagnostics.contains("fixture diagnostics"));
    }
    #[test]
    fn missing_saved_preset_and_unavailable_scene_do_not_run() {
        let (_temp, service, _, runtime) = fixture(false, false);
        assert!(service
            .start(PreviewRequest {
                scene: PreviewScene::Shading,
                ..request()
            })
            .is_err());
        service
            .start(PreviewRequest {
                preset: PreviewPreset::Saved(PresetId::new()),
                ..request()
            })
            .unwrap();
        assert_eq!(finish(&service).phase, PreviewPhase::Failed);
        assert_eq!(runtime.calls.load(Ordering::SeqCst), 0);
    }
    #[test]
    fn saved_depth_preset_is_explained_before_renderer_launch() {
        let (temp, service, _, runtime) = fixture(false, false);
        let mut shader = crate::test_support::included_shaders(temp.path()).remove(0);
        shader.requirements.depth_buffer = true;
        let preset = Preset {
            id: PresetId::new(),
            name: "Needs game depth".into(),
            effects: vec![effect(shader.id)],
        };
        let mut catalog = Catalog::default();
        catalog.shaders.push(shader);
        catalog.presets.push(preset.clone());
        service.repository.save(&catalog).unwrap();
        let before = std::fs::read(temp.path().join("catalog.json")).unwrap();
        service
            .start(PreviewRequest {
                preset: PreviewPreset::Saved(preset.id),
                ..request()
            })
            .unwrap();
        let status = finish(&service);
        assert_eq!(status.phase, PreviewPhase::Failed);
        assert!(status.message.contains("full compatibility"));
        assert!(status.message.to_lowercase().contains("depth"));
        assert_eq!(runtime.calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            before,
            std::fs::read(temp.path().join("catalog.json")).unwrap()
        );
    }

    #[test]
    fn busy_lifecycle_rejects_start_without_creating_session() {
        let (temp, service, lifecycle, _) = fixture(false, false);
        let _guard = lifecycle.begin().unwrap();
        assert!(matches!(
            service.start(request()),
            Err(AppError::Conflict(_))
        ));
        assert!(!temp.path().join("previews").exists());
        assert!(service.status().unwrap().is_none());
    }

    #[test]
    fn native_window_does_not_require_capture_tools_or_publish_fake_images() {
        let (temp, service, _, runtime) = fixture(false, false);
        runtime.capture_missing.store(true, Ordering::Release);
        let readiness = service.readiness().unwrap();
        assert!(!readiness.missing.is_empty());
        assert!(readiness.window_missing.is_empty());
        assert!(service.start(request()).is_err());
        let before = std::fs::read(temp.path().join("catalog.json")).unwrap();
        let started = service
            .start(PreviewRequest {
                presentation: PreviewPresentation::NativeWindow,
                scene: PreviewScene::Texture,
                ..request()
            })
            .unwrap();
        let status = finish(&service);
        assert_eq!(status.presentation, PreviewPresentation::NativeWindow);
        assert_eq!(status.phase, PreviewPhase::Complete);
        assert!(!status.baseline_ready && !status.applied_ready);
        assert_eq!((status.baseline_frame, status.applied_frame), (0, 0));
        assert!(service
            .image(started.id, PreviewImage::Baseline)
            .unwrap_err()
            .to_string()
            .contains("do not capture"));
        assert_eq!(
            std::fs::read(temp.path().join("catalog.json")).unwrap(),
            before
        );
    }
    #[test]
    fn native_window_rejects_cube_before_session_creation() {
        let (temp, service, _, runtime) = fixture(false, false);
        assert!(service
            .start(PreviewRequest {
                presentation: PreviewPresentation::NativeWindow,
                ..request()
            })
            .unwrap_err()
            .to_string()
            .contains("vkcube"));
        assert_eq!(runtime.calls.load(Ordering::SeqCst), 0);
        assert!(!temp.path().join("previews").exists());
    }
    #[test]
    fn native_window_shutdown_joins_worker_and_releases_lifecycle() {
        let (_temp, service, lifecycle, runtime) = fixture(true, false);
        service
            .start(PreviewRequest {
                presentation: PreviewPresentation::NativeWindow,
                scene: PreviewScene::Texture,
                ..request()
            })
            .unwrap();
        wait_for_the_scene_to_run(&runtime);
        assert!(lifecycle.begin().is_err());
        assert!(service
            .status()
            .unwrap()
            .unwrap()
            .message
            .contains("direct Vulkan"));
        service.shutdown();
        assert_eq!(finish(&service).phase, PreviewPhase::Cancelled);
        assert!(lifecycle.begin().is_ok());
    }
}
