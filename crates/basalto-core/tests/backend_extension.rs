//! Evidence of what adding a post-processing backend costs. A third adapter is
//! written against the public API of `basalto_core` only (an integration test
//! sees nothing else), registered after the two built-in adapters and used
//! through the same application services, execution engine and catalog format.
//! No other file changes for it.

// --- adapter start ---
use std::collections::BTreeMap;

use basalto_core::domain::{
    BackendCapabilities, BackendDetection, BackendId, BackendRole, Game, PostProcessingBackend,
    PreparedExecution, Preset, Shader, ShaderFormat, SystemContext,
};

/// A fictitious mechanism: a post-processing layer that applies the one effect
/// file this environment variable names.
const EFFECT_VARIABLE: &str = "BASALTO_DEMO_EFFECT";

/// The adapter implements the six methods the contract requires. The optional
/// ones keep their defaults: the mechanism has no compatibility rule beyond its
/// declared capabilities, and its plan writes no files.
struct DemoBackend;

impl PostProcessingBackend for DemoBackend {
    fn id(&self) -> BackendId {
        BackendId::new("demo-env").expect("static backend id")
    }

    fn name(&self) -> &'static str {
        "Demo (environment variable)"
    }

    fn role(&self) -> BackendRole {
        BackendRole::Experimental
    }

    // The variable names one file: one effect. The application enforces what
    // is declared here, for every backend.
    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            shader_formats: vec![ShaderFormat::ReshadeFx],
            max_effects: Some(1),
            external_textures: false,
            depth_buffer: false,
            runtime_parameters: false,
            curated_parameters: false,
            effect_ordering: false,
        }
    }

    // The mechanism has no program or file to find: it is always available.
    fn detection(&self, _context: &SystemContext) -> BackendDetection {
        BackendDetection::available()
    }

    // The plan is the game's own command with the variable added.
    fn prepare(
        &self,
        _context: &SystemContext,
        game: &Game,
        preset: &Preset,
        shaders: &[Shader],
    ) -> Result<PreparedExecution, String> {
        // Without an enabled effect the game starts with the variable unset.
        let mut environment = BTreeMap::new();
        if let Some(effect) = preset.effects.iter().find(|effect| effect.enabled) {
            let shader = shaders
                .iter()
                .find(|shader| shader.id == effect.shader_id)
                .ok_or_else(|| format!("shader {} is missing", effect.shader_id))?;
            environment.insert(
                EFFECT_VARIABLE.into(),
                shader.source_path.to_string_lossy().into_owned(),
            );
        }
        Ok(PreparedExecution {
            backend_id: self.id(),
            program: game.program().into(),
            arguments: game.arguments().to_vec(),
            working_directory: game.working_directory().map(Into::into),
            environment,
            generated_files: vec![],
            file_copies: vec![],
        })
    }
}
// --- adapter end ---

// The tests import only what they use beyond the adapter's own imports above.
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use basalto_core::{
    application::{
        ApplicationLifecycle, ApplyRequest, BackendRegistry, CatalogRepository, EvaluateRequest,
        PostProcessingService, PrepareRequest,
    },
    backends::built_in_backends,
    domain::{
        BackendPreference, Catalog, CompatibilityIssueCode, CompatibilityLevel,
        CompatibilitySeverity, ExecutionEnvironment, GameId, GraphicsApi, LaunchStatus,
        LaunchTarget, PresetEffect, PresetId, ShaderId, ShaderRequirements,
    },
    error::AppError,
    infrastructure::{JsonCatalogRepository, LocalExecutionEngine},
};

/// A catalog in a temporary directory and the services of the application,
/// wired as the desktop shell wires them, with one more backend in the registry.
struct Scenario {
    _root: tempfile::TempDir,
    repository: Arc<JsonCatalogRepository>,
    service: PostProcessingService,
    game_id: GameId,
    one_effect: PresetId,
    two_effects: PresetId,
    /// Source file of the effect that `one_effect` enables.
    effect_path: PathBuf,
    /// The file where the stand-in game writes the value of the variable.
    output: PathBuf,
}

/// Every directory is inside `root`. With no program search path and an empty
/// Vulkan layer override, the built-in backends find their tools on no machine.
fn isolated_context(root: &Path) -> SystemContext {
    SystemContext {
        application_data_directory: root.join("app-data"),
        user_config_directory: root.join("config"),
        user_data_directory: root.join("data"),
        home_directory: Some(root.join("home")),
        implicit_layer_override_directories: Some(vec![]),
        ..SystemContext::default()
    }
}

fn scenario(preference: BackendPreference) -> Scenario {
    let root = tempfile::tempdir().unwrap();
    let shaders: Vec<Shader> = ["First.fx", "Second.fx"]
        .into_iter()
        .map(|name| {
            let source_path = root.path().join(name);
            fs::write(&source_path, "// stand-in effect\n").unwrap();
            Shader {
                id: ShaderId::new(),
                name: name.into(),
                source_path,
                format: ShaderFormat::ReshadeFx,
                include_paths: vec![],
                texture_paths: vec![],
                requirements: ShaderRequirements::default(),
            }
        })
        .collect();
    let preset = |name: &str, shaders: &[Shader]| Preset {
        id: PresetId::new(),
        name: name.into(),
        effects: shaders
            .iter()
            .map(|shader| PresetEffect {
                shader_id: shader.id,
                enabled: true,
                parameters: BTreeMap::new(),
            })
            .collect(),
    };
    let one_effect = preset("One effect", &shaders[..1]);
    let two_effects = preset("Two effects", &shaders);
    let output = root.path().join("effect-seen-by-the-game.txt");
    // The stand-in game writes the value of the variable to the file named by
    // its argument, so a test can read what reached the process.
    let game = Game {
        id: GameId::new(),
        name: "Stand-in game".into(),
        launch_target: LaunchTarget::Command {
            program: "/bin/sh".into(),
            arguments: vec![
                "-c".into(),
                format!(r#"printf %s "${EFFECT_VARIABLE}" > "$1""#),
                "sh".into(),
                output.to_string_lossy().into_owned(),
            ],
            working_directory: None,
        },
        execution_environment: ExecutionEnvironment::Native,
        graphics_api: GraphicsApi::Vulkan,
        backend_preference: preference,
        assigned_preset_id: Some(one_effect.id),
    };
    let (game_id, one_effect_id, two_effects_id) = (game.id, one_effect.id, two_effects.id);
    let effect_path = shaders[0].source_path.clone();
    let repository = Arc::new(JsonCatalogRepository::new(root.path().join("catalog.json")));
    repository
        .save(&Catalog {
            games: vec![game],
            shaders,
            presets: vec![one_effect, two_effects],
            ..Catalog::default()
        })
        .unwrap();

    // The only step that names the new adapter: one more entry in the registry.
    let mut backends = built_in_backends();
    backends.push(Box::new(DemoBackend));
    let registry = Arc::new(BackendRegistry::new(backends));
    let context = isolated_context(root.path());
    let engine = Arc::new(LocalExecutionEngine::new(
        registry.managed_output_roots(&context),
        root.path().join("logs"),
    ));
    let service = PostProcessingService::new(
        repository.clone(),
        registry,
        context,
        engine,
        Arc::new(ApplicationLifecycle::default()),
    );
    Scenario {
        _root: root,
        repository,
        service,
        game_id,
        one_effect: one_effect_id,
        two_effects: two_effects_id,
        effect_path,
        output,
    }
}

#[test]
fn the_service_lists_the_new_backend_after_the_built_in_ones() {
    let scenario = scenario(BackendPreference::Automatic);

    let descriptors = scenario.service.backends();

    let listed: Vec<BackendId> = descriptors.iter().map(|item| item.id.clone()).collect();
    let mut expected: Vec<BackendId> = built_in_backends().iter().map(|item| item.id()).collect();
    assert_eq!(expected.len(), 2);
    expected.push(DemoBackend.id());
    assert_eq!(listed, expected);
    // What the interface receives for it; the frontend test in
    // src/features/backends/BackendsView.test.tsx renders this same descriptor.
    assert_eq!(
        serde_json::to_value(&descriptors[2]).unwrap(),
        serde_json::json!({
            "id": "demo-env",
            "name": "Demo (environment variable)",
            "role": "experimental",
            "capabilities": {
                "shaderFormats": ["reshadeFx"],
                "maxEffects": 1,
                "externalTextures": false,
                "depthBuffer": false,
                "runtimeParameters": false,
                "curatedParameters": false,
                "effectOrdering": false,
            },
            "availability": { "status": "available" },
            "detectedPath": null,
            "liveUpdates": false,
            "inGameOverlay": null,
            "managedBuild": false,
        })
    );
}

/// The adapter does not implement `compatibility`. What refuses the second
/// effect is the shared evaluation, from the limit the adapter declares.
#[test]
fn the_service_enforces_the_capabilities_the_new_backend_declares() {
    let scenario = scenario(BackendPreference::Specific(DemoBackend.id()));
    let evaluate = |preset_id| {
        scenario
            .service
            .evaluate(EvaluateRequest {
                game_id: scenario.game_id,
                preset_id,
                backend_id: DemoBackend.id(),
            })
            .unwrap()
    };

    let one = evaluate(scenario.one_effect);
    assert_eq!(one.level, CompatibilityLevel::Supported);
    assert_eq!(one.issues, vec![]);

    let two = evaluate(scenario.two_effects);
    assert_eq!(two.level, CompatibilityLevel::Unsupported);
    assert_eq!(two.issues.len(), 1);
    let reason = &two.issues[0];
    assert_eq!(reason.code, CompatibilityIssueCode::EffectCountUnsupported);
    assert_eq!(reason.severity, CompatibilitySeverity::Error);
    assert_eq!(
        reason.message,
        "This backend supports at most 1 enabled effect(s), but the preset enables 2."
    );

    // The game's own preference leads to the same refusal, with the reason kept.
    let refusal = scenario
        .service
        .prepare(PrepareRequest {
            game_id: scenario.game_id,
            preset_id: scenario.two_effects,
            backend_preference: None,
        })
        .unwrap_err();
    assert!(
        matches!(
            &refusal,
            AppError::Incompatible(id, message)
                if *id == DemoBackend.id() && message.contains(&reason.message)
        ),
        "{refusal:?}"
    );
}

#[test]
fn a_launch_planned_by_the_new_backend_reaches_a_real_process() {
    let scenario = scenario(BackendPreference::Specific(DemoBackend.id()));

    let launched = scenario
        .service
        .apply(ApplyRequest {
            game_id: scenario.game_id,
            preset_id: scenario.one_effect,
            backend_preference: None,
            allow_partial: false,
        })
        .unwrap();
    assert_eq!(launched.backend_id, DemoBackend.id());

    // The shell creates the file before it writes to it, so the test waits for
    // the process to exit, not for the file to exist.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut status = scenario.service.launch_status(launched.process_id);
    while status == LaunchStatus::Running && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        status = scenario.service.launch_status(launched.process_id);
    }
    assert!(
        matches!(&status, LaunchStatus::Exited(exit) if exit.code == Some(0)),
        "{status:?}"
    );
    assert_eq!(
        PathBuf::from(fs::read_to_string(&scenario.output).unwrap()),
        scenario.effect_path
    );
}

#[test]
fn automatic_selection_resolves_to_the_new_backend() {
    let scenario = scenario(BackendPreference::Automatic);
    // Automatic selection keeps the first registered backend on a tie. The
    // built-in ones are unavailable here, so registration order decides nothing.
    for built_in in &scenario.service.backends()[..2] {
        assert!(!built_in.availability.is_available(), "{built_in:?}");
    }

    let plan = scenario
        .service
        .prepare(PrepareRequest {
            game_id: scenario.game_id,
            preset_id: scenario.one_effect,
            backend_preference: None,
        })
        .unwrap();

    assert_eq!(plan.execution.backend_id, DemoBackend.id());
    assert_eq!(plan.compatibility.level, CompatibilityLevel::Supported);
    assert_eq!(
        plan.execution.environment,
        BTreeMap::from([(
            EFFECT_VARIABLE.to_owned(),
            scenario.effect_path.to_string_lossy().into_owned()
        )])
    );
}

#[test]
fn the_catalog_stores_the_new_backend_in_the_format_of_a_built_in_one() {
    let scenario = scenario(BackendPreference::Specific(DemoBackend.id()));
    // The same game twice; only the id and the preferred backend differ.
    let mut catalog = scenario.repository.load().unwrap();
    let mut twin = catalog.games[0].clone();
    twin.id = GameId::new();
    twin.backend_preference = BackendPreference::Specific(built_in_backends()[0].id());
    catalog.games.push(twin);

    scenario.repository.save(&catalog).unwrap();

    assert_eq!(scenario.repository.load().unwrap(), catalog);
    let stored: serde_json::Value =
        serde_json::from_slice(&fs::read(scenario.repository.path()).unwrap()).unwrap();
    let preference = |game: usize| &stored["games"][game]["backendPreference"];
    assert_eq!(
        preference(0),
        &serde_json::json!({ "kind": "specific", "backendId": "demo-env" })
    );
    let keys =
        |game: usize| -> Vec<&String> { preference(game).as_object().unwrap().keys().collect() };
    assert_eq!(keys(0), keys(1));
    assert_eq!(preference(0)["kind"], preference(1)["kind"]);
}
