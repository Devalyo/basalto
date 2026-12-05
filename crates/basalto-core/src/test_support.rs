//! Test-only builders and fixtures. Defaults describe a native Vulkan game and a
//! standalone ReShade FX shader; tests state only the fields they depend on.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use crate::{
    application::{CatalogRepository, ExecutionEngine, ImportShaderRequest, StarterLibrary},
    domain::{
        BackendCapabilities, BackendDetection, BackendId, BackendPreference, BackendRole, Catalog,
        CompatibilityIssue, ExecutionEnvironment, ExecutionOutcome, Game, GameId, GeneratedFile,
        GraphicsApi, InGameMenu, LaunchTarget, PostProcessingBackend, PreparedExecution, Preset,
        PresetEffect, PresetId, Shader, ShaderFormat, ShaderId, ShaderRequirements, SystemContext,
    },
    error::AppError,
    infrastructure::{EmbeddedStarterLibrary, ManagedVkBasaltStore, RuntimeDependencyProbe},
};

/// Says that a test did not run, and why, on the process's own standard error.
/// `eprintln!` would not do: the test harness shows what a passing test printed
/// only on request, and a skipped check must not look like a passed one.
pub(crate) fn report_skipped(test: &str, reason: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "SKIPPED {test}: {reason}");
}

/// Waits until `condition` holds, looking every few milliseconds. Panics,
/// naming `what` was awaited, when it still does not hold after ten seconds.
#[track_caller]
pub(crate) fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The manifest by which a vkBasalt installed for the whole system is found.
pub(crate) const SYSTEM_VKBASALT_MANIFEST: &str =
    "/usr/share/vulkan/implicit_layer.d/VkLayer_vkb_post_processing.json";

/// Where `ContextBuilder::gamescope` says Gamescope is installed.
pub(crate) const GAMESCOPE_PROGRAM: &str = "/usr/bin/gamescope";

pub(crate) struct ContextBuilder {
    context: SystemContext,
}

/// A system with nothing installed, where no path exists except those the
/// filesystem really has. A test adds what it depends on.
pub(crate) fn context() -> ContextBuilder {
    ContextBuilder {
        context: SystemContext::default(),
    }
}

impl ContextBuilder {
    /// Basalto keeps its data, the files it generates included, in `directory`.
    pub(crate) fn application_data(mut self, directory: impl Into<PathBuf>) -> Self {
        self.context.application_data_directory = directory.into();
        self
    }

    /// A vkBasalt installed for the whole system (not Basalto's included build).
    pub(crate) fn system_vkbasalt(self) -> Self {
        self.existing([SYSTEM_VKBASALT_MANIFEST])
    }

    /// Gamescope is installed, at `GAMESCOPE_PROGRAM`.
    pub(crate) fn gamescope(mut self) -> Self {
        self.context.executable_search_paths.push("/usr/bin".into());
        self.existing([GAMESCOPE_PROGRAM])
    }

    /// These files or directories exist, whatever the filesystem holds.
    pub(crate) fn existing<P: Into<PathBuf>>(mut self, paths: impl IntoIterator<Item = P>) -> Self {
        self.context
            .existing_paths
            .extend(paths.into_iter().map(Into::into));
        self
    }

    pub(crate) fn build(self) -> SystemContext {
        self.context
    }
}

/// A catalog repository that loads an empty catalog and refuses every save.
pub(crate) struct SaveFailingRepository;

impl CatalogRepository for SaveFailingRepository {
    fn load(&self) -> Result<Catalog, AppError> {
        Ok(Catalog::default())
    }

    fn save(&self, _catalog: &Catalog) -> Result<(), AppError> {
        Err(AppError::Persistence("forced save failure".into()))
    }
}

/// An execution engine that starts nothing: it counts the launches asked of
/// it and keeps the plans whose files it was asked to publish.
#[derive(Default)]
pub(crate) struct CountingEngine {
    pub(crate) launches: AtomicU32,
    pub(crate) published: Mutex<Vec<PreparedExecution>>,
}

impl ExecutionEngine for CountingEngine {
    fn publish_files(&self, execution: &PreparedExecution) -> Result<(), String> {
        self.published.lock().unwrap().push(execution.clone());
        Ok(())
    }

    fn execute(&self, _execution: &PreparedExecution) -> Result<ExecutionOutcome, String> {
        self.launches.fetch_add(1, Ordering::SeqCst);
        Ok(ExecutionOutcome {
            process_id: 42,
            stdout_log_path: "/logs/stdout.log".into(),
            stderr_log_path: "/logs/stderr.log".into(),
        })
    }
}

/// A backend for tests of the application's own rules: every answer it gives
/// is set by the test, so no rule of a real mechanism takes part.
///
/// As created it is available, declares every capability, has no issue of its
/// own, and plans the game's own command with one file, `FakeBackend::FILE`.
/// The builder methods change one answer each. It records the calls that plan
/// or change something (`calls`), and holds what a test says was changed
/// inside a game (`change_in_game`), as a real backend's overlay would.
///
/// A clone shares the recorded calls and the in-game changes with the
/// original: a test gives one to the registry (`boxed`) and keeps the other.
#[derive(Clone)]
pub(crate) struct FakeBackend {
    id: BackendId,
    detection: BackendDetection,
    capabilities: BackendCapabilities,
    issues: Vec<CompatibilityIssue>,
    environment: BTreeMap<String, String>,
    files: Vec<String>,
    played: Arc<Mutex<Played>>,
}

/// What happened to a `FakeBackend` while a test ran.
#[derive(Default)]
struct Played {
    calls: Vec<FakeCall>,
    in_game: Vec<(GameId, Preset)>,
}

/// A call a `FakeBackend` received that plans or changes something.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FakeCall {
    /// `prepare`: the plan for `game` with `preset` was asked for.
    Prepare { game: GameId, preset: Preset },
    /// `offer_in_game`: the presets and the library's shaders `game` may offer,
    /// both in the order received.
    OfferInGame {
        game: GameId,
        presets: Vec<Preset>,
        library: Vec<ShaderId>,
    },
    /// `clear_in_game_changes`: told to forget what was changed in the game.
    ClearInGameChanges(GameId),
}

/// Every capability, for ReShade FX effects in any number.
pub(crate) fn every_capability() -> BackendCapabilities {
    BackendCapabilities {
        shader_formats: vec![ShaderFormat::ReshadeFx],
        max_effects: None,
        external_textures: true,
        depth_buffer: true,
        runtime_parameters: true,
        curated_parameters: true,
        effect_ordering: true,
    }
}

impl FakeBackend {
    /// The name every fake backend reports.
    pub(crate) const NAME: &'static str = "Fake backend";
    /// The file a plan writes unless `files` says otherwise.
    pub(crate) const FILE: &'static str = "effects.conf";

    pub(crate) fn new(id: &str) -> Self {
        Self {
            id: BackendId::new(id).expect("a valid backend id"),
            detection: BackendDetection::available(),
            capabilities: every_capability(),
            issues: Vec::new(),
            environment: BTreeMap::new(),
            files: vec![Self::FILE.into()],
            played: Arc::default(),
        }
    }

    /// What its inspection of the system finds: availability, detected path,
    /// live updates, in-game overlay and managed build.
    pub(crate) fn detection(mut self, detection: BackendDetection) -> Self {
        self.detection = detection;
        self
    }

    /// Its rewritten files reach a game that is already running.
    pub(crate) fn live_updates(mut self) -> Self {
        self.detection.live_updates = true;
        self
    }

    /// The capabilities it declares.
    pub(crate) fn capabilities(mut self, capabilities: BackendCapabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    /// The issues of its own mechanism, for every game and preset.
    pub(crate) fn issues(mut self, issues: Vec<CompatibilityIssue>) -> Self {
        self.issues = issues;
        self
    }

    /// The environment its plan gives the game.
    pub(crate) fn environment<const N: usize>(mut self, variables: [(&str, &str); N]) -> Self {
        self.environment = variables
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();
        self
    }

    /// The files its plan writes, by name; none makes a plan without files.
    pub(crate) fn files<const N: usize>(mut self, names: [&str; N]) -> Self {
        self.files = names.map(str::to_owned).to_vec();
        self
    }

    /// This backend as a registry takes it.
    pub(crate) fn boxed(&self) -> Box<dyn PostProcessingBackend> {
        Box::new(self.clone())
    }

    /// Where its plans write the files of `game`: one directory per game.
    pub(crate) fn directory(&self, context: &SystemContext, game: GameId) -> PathBuf {
        self.root(context).join(game.to_string())
    }

    /// From now on `game` shows `preset`: changes made inside the game, which
    /// `in_game_changes` reports until they are cleared.
    pub(crate) fn change_in_game(&self, game: GameId, preset: Preset) {
        let mut played = self.played.lock().unwrap();
        played.in_game.retain(|(changed, _)| *changed != game);
        played.in_game.push((game, preset));
    }

    /// The calls received so far, in order.
    pub(crate) fn calls(&self) -> Vec<FakeCall> {
        self.played.lock().unwrap().calls.clone()
    }

    fn root(&self, context: &SystemContext) -> PathBuf {
        context
            .application_data_directory
            .join("generated")
            .join(self.id.as_str())
    }

    fn record(&self, call: FakeCall) {
        self.played.lock().unwrap().calls.push(call);
    }
}

impl PostProcessingBackend for FakeBackend {
    fn id(&self) -> BackendId {
        self.id.clone()
    }

    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn role(&self) -> BackendRole {
        BackendRole::Experimental
    }

    fn capabilities(&self) -> BackendCapabilities {
        self.capabilities.clone()
    }

    fn detection(&self, _context: &SystemContext) -> BackendDetection {
        self.detection.clone()
    }

    /// The game's own command with the configured environment. Each file
    /// holds the id of the preset the plan was made for.
    fn prepare(
        &self,
        context: &SystemContext,
        game: &Game,
        preset: &Preset,
        _shaders: &[Shader],
    ) -> Result<PreparedExecution, String> {
        self.record(FakeCall::Prepare {
            game: game.id,
            preset: preset.clone(),
        });
        let directory = self.directory(context, game.id);
        Ok(PreparedExecution {
            backend_id: self.id.clone(),
            program: game.program().into(),
            arguments: game.arguments().to_vec(),
            working_directory: game.working_directory().map(Into::into),
            environment: self.environment.clone(),
            generated_files: self
                .files
                .iter()
                .map(|name| GeneratedFile {
                    path: directory.join(name),
                    contents: format!("{}\n", preset.id),
                })
                .collect(),
            file_copies: vec![],
        })
    }

    fn compatibility(
        &self,
        _context: &SystemContext,
        _game: &Game,
        _preset: &Preset,
        _shaders: &[Shader],
    ) -> Vec<CompatibilityIssue> {
        self.issues.clone()
    }

    fn managed_output_roots(&self, context: &SystemContext) -> Vec<PathBuf> {
        if self.files.is_empty() {
            Vec::new()
        } else {
            vec![self.root(context)]
        }
    }

    fn offer_in_game(
        &self,
        _context: &SystemContext,
        game: &Game,
        _applied: &Preset,
        _execution: &mut PreparedExecution,
        menu: &InGameMenu<'_>,
        _shaders: &[Shader],
    ) -> Result<(), String> {
        self.record(FakeCall::OfferInGame {
            game: game.id,
            presets: menu
                .presets
                .iter()
                .map(|preset| (*preset).clone())
                .collect(),
            library: menu.library.iter().map(|shader| shader.id).collect(),
        });
        Ok(())
    }

    fn in_game_changes(
        &self,
        _context: &SystemContext,
        game: &Game,
        _current: Option<&Preset>,
        _presets: &[Preset],
        _shaders: &[Shader],
    ) -> Result<Option<Preset>, String> {
        let played = self.played.lock().unwrap();
        Ok(played
            .in_game
            .iter()
            .find(|(changed, _)| *changed == game.id)
            .map(|(_, preset)| preset.clone()))
    }

    fn clear_in_game_changes(&self, _context: &SystemContext, game: &Game) -> Result<(), String> {
        let mut played = self.played.lock().unwrap();
        played.in_game.retain(|(changed, _)| *changed != game.id);
        played.calls.push(FakeCall::ClearInGameChanges(game.id));
        Ok(())
    }
}

/// Enables the included vkBasalt build under `application_data` and returns the
/// path of its layer manifest. The host's loader is not asked whether it can
/// load the library, so the result is the same on every test machine.
pub(crate) fn enable_managed_vkbasalt(application_data: &Path) -> PathBuf {
    struct AnyHost;
    impl RuntimeDependencyProbe for AnyHost {
        fn check(&self, _library: &Path) -> Result<(), String> {
            Ok(())
        }
    }
    let store = ManagedVkBasaltStore::with_probe(application_data, Arc::new(AnyHost));
    store
        .enable(&store.inspect().revision)
        .expect("the included build is enabled");
    store.root().join("layers").join("vkBasalt.json")
}

pub(crate) struct GameBuilder {
    game: Game,
}

/// A native Vulkan game named "Demo" launched by `program` without arguments.
pub(crate) fn game(program: impl Into<PathBuf>) -> GameBuilder {
    GameBuilder {
        game: Game {
            id: GameId::new(),
            name: "Demo".into(),
            launch_target: LaunchTarget::Command {
                program: program.into(),
                arguments: vec![],
                working_directory: None,
            },
            execution_environment: ExecutionEnvironment::Native,
            graphics_api: GraphicsApi::Vulkan,
            backend_preference: BackendPreference::Automatic,
            assigned_preset_id: None,
        },
    }
}

impl GameBuilder {
    pub(crate) fn id(mut self, id: GameId) -> Self {
        self.game.id = id;
        self
    }

    pub(crate) fn name(mut self, name: &str) -> Self {
        self.game.name = name.into();
        self
    }

    pub(crate) fn arguments<S: Into<String>>(
        mut self,
        values: impl IntoIterator<Item = S>,
    ) -> Self {
        let LaunchTarget::Command { arguments, .. } = &mut self.game.launch_target;
        *arguments = values.into_iter().map(Into::into).collect();
        self
    }

    pub(crate) fn working_directory(mut self, directory: impl Into<PathBuf>) -> Self {
        let LaunchTarget::Command {
            working_directory, ..
        } = &mut self.game.launch_target;
        *working_directory = Some(directory.into());
        self
    }

    pub(crate) fn environment(mut self, environment: ExecutionEnvironment) -> Self {
        self.game.execution_environment = environment;
        self
    }

    pub(crate) fn api(mut self, api: GraphicsApi) -> Self {
        self.game.graphics_api = api;
        self
    }

    pub(crate) fn backend(mut self, preference: BackendPreference) -> Self {
        self.game.backend_preference = preference;
        self
    }

    pub(crate) fn preset(mut self, preset: PresetId) -> Self {
        self.game.assigned_preset_id = Some(preset);
        self
    }

    pub(crate) fn build(self) -> Game {
        self.game
    }
}

pub(crate) struct ShaderBuilder {
    shader: Shader,
}

/// A standalone ReShade FX shader named "Demo" with no declared requirements.
pub(crate) fn shader(source: impl Into<PathBuf>) -> ShaderBuilder {
    ShaderBuilder {
        shader: Shader {
            id: ShaderId::new(),
            name: "Demo".into(),
            source_path: source.into(),
            format: ShaderFormat::ReshadeFx,
            include_paths: vec![],
            texture_paths: vec![],
            requirements: ShaderRequirements::default(),
        },
    }
}

impl ShaderBuilder {
    pub(crate) fn name(mut self, name: &str) -> Self {
        self.shader.name = name.into();
        self
    }

    pub(crate) fn includes(mut self, paths: &[&str]) -> Self {
        self.shader.include_paths = paths.iter().map(PathBuf::from).collect();
        self
    }

    pub(crate) fn textures(mut self, paths: &[&str]) -> Self {
        self.shader.texture_paths = paths.iter().map(PathBuf::from).collect();
        self
    }

    pub(crate) fn requirements(mut self, requirements: ShaderRequirements) -> Self {
        self.shader.requirements = requirements;
        self
    }

    pub(crate) fn build(self) -> Shader {
        self.shader
    }
}

/// One entry of a preset: `shader_id` enabled, with no parameter overrides.
pub(crate) fn effect(shader_id: ShaderId) -> PresetEffect {
    PresetEffect {
        shader_id,
        enabled: true,
        parameters: BTreeMap::new(),
    }
}

/// A preset named "Demo" enabling each shader in order, without overrides.
pub(crate) fn preset(shader_ids: impl IntoIterator<Item = ShaderId>) -> Preset {
    Preset {
        id: PresetId::new(),
        name: "Demo".into(),
        effects: shader_ids.into_iter().map(effect).collect(),
    }
}

/// A catalog in which `game` is assigned a one-effect preset of `shader`.
pub(crate) fn single_effect_catalog(game: GameBuilder, shader: Shader) -> Catalog {
    let preset = preset([shader.id]);
    Catalog {
        games: vec![game.preset(preset.id).build()],
        shaders: vec![shader],
        presets: vec![preset],
        ..Catalog::default()
    }
}

/// Imports `source` as a standalone ReShade FX shader named "Demo".
pub(crate) fn import_request(source: impl Into<PathBuf>) -> ImportShaderRequest {
    ImportShaderRequest {
        name: "Demo".into(),
        source_path: source.into(),
        format: ShaderFormat::ReshadeFx,
        include_paths: vec![],
        texture_paths: vec![],
        requirements: ShaderRequirements::default(),
    }
}

/// The included effects, with their files written under `application_data`, as
/// the shaders a catalog registers for them.
pub(crate) fn included_shaders(application_data: &Path) -> Vec<Shader> {
    let library = EmbeddedStarterLibrary::new(application_data);
    library
        .materialize()
        .expect("the included effects are written");
    library.shaders()
}

/// The registered starter shader whose packaged file is `file_name`.
pub(crate) fn starter_shader(shaders: &[Shader], file_name: &str) -> Shader {
    shaders
        .iter()
        .find(|shader| {
            shader
                .source_path
                .file_name()
                .is_some_and(|name| name == file_name)
        })
        .unwrap_or_else(|| panic!("starter shader {file_name} is registered"))
        .clone()
}
