//! What the example programs share. Each program checks one thing against real
//! graphics and says so in its own file; this module is the setup they all
//! repeat: an isolated evidence directory that is kept, the system as Basalto
//! detects it, and the services wired as the desktop shell wires them
//! (`src-tauri/src/lib.rs`). Nothing here reads or changes the user's catalog.
//!
//! It is a directory so that Cargo does not take it for an example. Each
//! program uses a part of it, hence the lint exception.
#![allow(dead_code)]

use std::{
    collections::BTreeMap,
    error::Error,
    fmt::Display,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use basalto_core::{
    application::{
        ApplicationLifecycle, BackendRegistry, CatalogService, PostProcessingService,
        PreviewService, StarterLibrary,
    },
    backends::{built_in_backends, native_preview_backend, VkBasaltBackend},
    domain::{
        BackendPreference, ExecutionEnvironment, Game, GameId, GraphicsApi, LaunchTarget,
        ManagedBackendStatus, PostProcessingBackend, PresetEffect, PresetId, Shader, ShaderId,
        SystemContext,
    },
    infrastructure::{
        detect_system_context, EmbeddedStarterLibrary, JsonCatalogRepository, LocalExecutionEngine,
        LocalShaderLibrary, ManagedVkBasaltStore, NativePreviewRuntime,
    },
};

pub type Failure = Box<dyn Error>;

/// One run of an example: its evidence directory and what every service of
/// the run is built from.
pub struct Bench {
    /// The evidence directory: new, temporary, and kept when the program ends.
    pub root: PathBuf,
    /// The system as the desktop application detects it, except that
    /// Basalto's own data is in `<root>/app-data`.
    pub context: SystemContext,
    /// The catalog of the run, `<root>/catalog.json`.
    pub repository: Arc<JsonCatalogRepository>,
    pub registry: Arc<BackendRegistry>,
    /// Shared by every service of the run, as in the application.
    pub lifecycle: Arc<ApplicationLifecycle>,
}

impl Bench {
    /// A run with the built-in backends, as the application registers them.
    /// `prefix` starts the name of the evidence directory, whose path is printed.
    pub fn new(prefix: &str) -> Result<Self, Failure> {
        Self::with_backends(prefix, built_in_backends())
    }

    /// A run with these backends only.
    pub fn with_backends(
        prefix: &str,
        backends: Vec<Box<dyn PostProcessingBackend>>,
    ) -> Result<Self, Failure> {
        let root = tempfile::Builder::new().prefix(prefix).tempdir()?.keep();
        println!("Evidence root: {}", root.display());
        Ok(Self {
            context: detect_system_context(root.join("app-data")),
            repository: Arc::new(JsonCatalogRepository::new(root.join("catalog.json"))),
            registry: Arc::new(BackendRegistry::new(backends)),
            lifecycle: Arc::new(ApplicationLifecycle::default()),
            root,
        })
    }

    /// Enables the vkBasalt build Basalto includes, inside this run's data,
    /// and returns its status afterwards.
    pub fn enable_included_vkbasalt(&self) -> Result<ManagedBackendStatus, Failure> {
        let store = ManagedVkBasaltStore::new(&self.context.application_data_directory);
        store.enable(&store.inspect().revision)?;
        Ok(store.inspect())
    }

    /// The included effects of this run. It writes nothing until asked to.
    pub fn starter_library(&self) -> Arc<EmbeddedStarterLibrary> {
        Arc::new(EmbeddedStarterLibrary::new(
            &self.context.application_data_directory,
        ))
    }

    /// Writes the included effects' files and returns the effects as the
    /// shaders a catalog registers.
    pub fn included_effects(&self) -> Result<Vec<Shader>, Failure> {
        let library = self.starter_library();
        library.materialize()?;
        Ok(library.shaders())
    }

    /// The service that evaluates, prepares and launches, with the local
    /// execution engine. Launch logs go to `<root>/logs`.
    pub fn post_processing_service(&self) -> PostProcessingService {
        let engine = Arc::new(LocalExecutionEngine::new(
            self.registry.managed_output_roots(&self.context),
            self.root.join("logs"),
        ));
        PostProcessingService::new(
            self.repository.clone(),
            self.registry.clone(),
            self.context.clone(),
            engine,
            self.lifecycle.clone(),
        )
    }

    /// The service that edits the catalog of the run.
    pub fn catalog_service(&self) -> CatalogService {
        let shaders = self
            .context
            .application_data_directory
            .join("library/shaders");
        CatalogService::new(
            self.repository.clone(),
            Arc::new(LocalShaderLibrary::new(shaders)),
            self.lifecycle.clone(),
        )
    }

    /// The service behind the Preview screen, with the native runtime and the
    /// backend the preview is qualified against. `library` holds the included
    /// effects a starter preset is previewed with.
    pub fn preview_service(&self, library: Arc<EmbeddedStarterLibrary>) -> PreviewService {
        let runtime = Arc::new(NativePreviewRuntime::new(
            self.context.clone(),
            self.registry.managed_output_roots(&self.context),
            native_preview_backend(),
        ));
        PreviewService::new(
            self.repository.clone(),
            self.registry.clone(),
            self.context.clone(),
            self.lifecycle.clone(),
            runtime,
            library,
            native_preview_backend(),
        )
    }

    /// `vkcube` from the search path as a game: native, Vulkan, set to use
    /// vkBasalt and assigned `preset`.
    pub fn vkcube(&self, arguments: &[&str], preset: PresetId) -> Result<Game, Failure> {
        Ok(Game {
            id: GameId::new(),
            name: "vkcube".into(),
            launch_target: LaunchTarget::Command {
                program: self
                    .context
                    .find_executable("vkcube")
                    .ok_or("vkcube not found")?,
                arguments: arguments.iter().map(|&argument| argument.into()).collect(),
                working_directory: None,
            },
            execution_environment: ExecutionEnvironment::Native,
            graphics_api: GraphicsApi::Vulkan,
            backend_preference: BackendPreference::Specific(VkBasaltBackend.id()),
            assigned_preset_id: Some(preset),
        })
    }
}

/// The included effect called `name`, among `effects`.
pub fn named(effects: &[Shader], name: &str) -> Result<Shader, Failure> {
    effects
        .iter()
        .find(|shader| shader.name == name)
        .cloned()
        .ok_or_else(|| format!("included {name} effect is missing").into())
}

/// One entry of a preset: the shader enabled, at its default values.
pub fn effect(shader_id: ShaderId) -> PresetEffect {
    PresetEffect {
        shader_id,
        enabled: true,
        parameters: BTreeMap::new(),
    }
}

/// Looks every 50 ms until `done` says so or `limit` has passed, and returns
/// whether it did.
pub fn wait_until(
    limit: Duration,
    mut done: impl FnMut() -> Result<bool, Failure>,
) -> Result<bool, Failure> {
    let deadline = Instant::now() + limit;
    while !done()? {
        if Instant::now() > deadline {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(true)
}

/// The same wait, as an error that names `what` was awaited when `limit` passes.
pub fn wait_for(
    what: impl Display,
    limit: Duration,
    done: impl FnMut() -> Result<bool, Failure>,
) -> Result<(), Failure> {
    if wait_until(limit, done)? {
        Ok(())
    } else {
        Err(format!("timed out waiting for {what}").into())
    }
}

/// Asks the process a launch started to end, as closing its window would.
pub fn stop(process_id: u32) {
    let _ = std::process::Command::new("kill")
        .arg(process_id.to_string())
        .status();
}
