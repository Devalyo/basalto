//! Applying a preset to a game through a backend.
//!
//! `PostProcessingService` has three features, one file each:
//!
//! - this file: the service, its request and response types, and the launch
//!   (`evaluate`, `prepare`, `apply`);
//! - `live_update.rs`: sending a changed preset or assignment to the games that
//!   use it, without starting anything;
//! - `in_game_changes.rs`: reading back, summarising and discarding what the
//!   user changed inside a game.
use std::{path::PathBuf, sync::Arc};

use serde::{Deserialize, Serialize};

use crate::{
    domain::{
        BackendDescriptor, BackendId, BackendPreference, Catalog, CompatibilityLevel,
        CompatibilityResult, Game, GameId, InGameMenu, LaunchStatus, PostProcessingBackend,
        PreparedExecution, Preset, PresetId, SystemContext,
    },
    error::AppError,
};

use super::{ApplicationLifecycle, BackendRegistry, CatalogRepository, ExecutionEngine};

/// The fields are visible to the application layer because the other two
/// features of the service are written in sibling modules.
pub struct PostProcessingService {
    pub(super) repository: Arc<dyn CatalogRepository>,
    pub(super) registry: Arc<BackendRegistry>,
    pub(super) context: SystemContext,
    pub(super) execution_engine: Arc<dyn ExecutionEngine>,
    pub(super) lifecycle: Arc<ApplicationLifecycle>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluateRequest {
    pub game_id: GameId,
    pub preset_id: PresetId,
    pub backend_id: BackendId,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepareRequest {
    pub game_id: GameId,
    pub preset_id: PresetId,
    pub backend_preference: Option<BackendPreference>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparationResult {
    pub compatibility: CompatibilityResult,
    pub execution: PreparedExecution,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyRequest {
    pub game_id: GameId,
    pub preset_id: PresetId,
    pub backend_preference: Option<BackendPreference>,
    #[serde(default)]
    pub allow_partial: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyResult {
    pub backend_id: BackendId,
    pub process_id: u32,
    pub stdout_log_path: PathBuf,
    pub stderr_log_path: PathBuf,
    pub compatibility: CompatibilityResult,
}

/// What sending a preset to the games that use it did, game by game. A game
/// whose files were only written for its next launch is in neither list.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LiveUpdateResult {
    /// Games whose files were rewritten through a backend that updates a
    /// running game. Basalto keeps no record of running games: the change shows
    /// at once in such a game if it is running, and on its next launch if not.
    pub games: Vec<String>,
    /// Games that could not be updated, each with the reason.
    pub skipped: Vec<LiveSkip>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LiveSkip {
    pub game: String,
    pub reason: String,
}

/// Changes made in a running game (in the overlay) to its assigned preset.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InGameChanges {
    /// The assigned preset with the changes applied, ready to save.
    pub preset: Preset,
    /// One line per change, for example "Vignette off" or "Exposure (stops) 0.25 → 0.75".
    pub summary: Vec<String>,
}

/// A launch plan with the game it starts and the backend that made it.
struct LaunchPlan<'a> {
    game: &'a Game,
    backend: &'a dyn PostProcessingBackend,
    preparation: PreparationResult,
}

impl PostProcessingService {
    pub fn new(
        repository: Arc<dyn CatalogRepository>,
        registry: Arc<BackendRegistry>,
        context: SystemContext,
        execution_engine: Arc<dyn ExecutionEngine>,
        lifecycle: Arc<ApplicationLifecycle>,
    ) -> Self {
        Self {
            repository,
            registry,
            context,
            execution_engine,
            lifecycle,
        }
    }

    pub fn backends(&self) -> Vec<BackendDescriptor> {
        self.registry.descriptors(&self.context)
    }

    pub fn evaluate(&self, request: EvaluateRequest) -> Result<CompatibilityResult, AppError> {
        let _guard = self.lifecycle.begin()?;
        let catalog = self.repository.load()?;
        let (game, preset) = find_game_and_preset(&catalog, request.game_id, request.preset_id)?;
        self.registry.evaluate(
            &self.context,
            &request.backend_id,
            game,
            preset,
            &catalog.shaders,
        )
    }

    pub fn prepare(&self, request: PrepareRequest) -> Result<PreparationResult, AppError> {
        let _guard = self.lifecycle.begin()?;
        let catalog = self.repository.load()?;
        Ok(self.plan_launch(&catalog, request)?.preparation)
    }

    /// Resolves the backend and plans the launch, for `prepare`, which returns
    /// the plan, and for `apply`, which executes it. Callers hold the lifecycle
    /// guard.
    fn plan_launch<'a>(
        &'a self,
        catalog: &'a Catalog,
        request: PrepareRequest,
    ) -> Result<LaunchPlan<'a>, AppError> {
        let (game, preset) = find_game_and_preset(catalog, request.game_id, request.preset_id)?;
        let preference = request
            .backend_preference
            .as_ref()
            .unwrap_or(&game.backend_preference);
        let resolved =
            self.registry
                .resolve(&self.context, preference, game, preset, &catalog.shaders)?;
        let backend = resolved.backend;
        let mut execution = backend
            .prepare(&self.context, game, preset, &catalog.shaders)
            .map_err(AppError::Backend)?;
        // The plan shows every file the launch writes, the in-game menu's included.
        self.offer_in_game(catalog, game, backend, preset, &mut execution)?;
        Ok(LaunchPlan {
            game,
            backend,
            preparation: PreparationResult {
                compatibility: resolved.compatibility,
                execution,
            },
        })
    }

    pub fn apply(&self, request: ApplyRequest) -> Result<ApplyResult, AppError> {
        let _guard = self.lifecycle.begin()?;
        let catalog = self.repository.load()?;
        let LaunchPlan {
            game,
            backend,
            preparation,
        } = self.plan_launch(
            &catalog,
            PrepareRequest {
                game_id: request.game_id,
                preset_id: request.preset_id,
                backend_preference: request.backend_preference,
            },
        )?;
        if preparation.compatibility.level == CompatibilityLevel::Partial && !request.allow_partial
        {
            return Err(AppError::PartialConfirmationRequired);
        }
        // The game starts from the written configuration, so changes made in an
        // earlier run are saved or discarded first, never overwritten silently.
        if self.has_unsaved_in_game_changes(&catalog, game, backend)? {
            return Err(AppError::InGameChangesPending(game.name.clone()));
        }
        backend
            .clear_in_game_changes(&self.context, game)
            .map_err(AppError::Backend)?;
        let outcome = self
            .execution_engine
            .execute(&preparation.execution)
            .map_err(AppError::Execution)?;
        Ok(ApplyResult {
            backend_id: preparation.execution.backend_id,
            process_id: outcome.process_id,
            stdout_log_path: outcome.stdout_log_path,
            stderr_log_path: outcome.stderr_log_path,
            compatibility: preparation.compatibility,
        })
    }

    /// Whether a game started by `apply` is still running or how it ended, so the
    /// UI can report a game that exits right after starting. Read-only: it takes
    /// no lifecycle guard and touches neither the catalog nor the backends.
    pub fn launch_status(&self, process_id: u32) -> LaunchStatus {
        self.execution_engine.launch_status(process_id)
    }

    /// Offers the presets and effects the running game may switch to or try, when
    /// its backend has such choices (an in-game overlay). The backend picks the
    /// candidates it can run; this runs on every live update, so it stays cheap.
    pub(super) fn offer_in_game(
        &self,
        catalog: &Catalog,
        game: &Game,
        backend: &dyn PostProcessingBackend,
        applied: &Preset,
        execution: &mut PreparedExecution,
    ) -> Result<(), AppError> {
        let presets = catalog
            .presets
            .iter()
            .map(|preset| {
                if preset.id == applied.id {
                    applied
                } else {
                    preset
                }
            })
            .collect();
        let mut library: Vec<_> = catalog
            .shaders
            .iter()
            .filter(|shader| !catalog.hidden_shader_ids.contains(&shader.id))
            .collect();
        library.sort_by_key(|shader| shader.name.to_lowercase());
        let menu = InGameMenu { presets, library };
        backend
            .offer_in_game(
                &self.context,
                game,
                applied,
                execution,
                &menu,
                &catalog.shaders,
            )
            .map_err(AppError::Backend)
    }
}

/// The preset a game without one shows: no effects.
pub(super) fn no_effects() -> Preset {
    Preset {
        id: PresetId::new(),
        name: "No effects".into(),
        effects: vec![],
    }
}

fn find_game_and_preset(
    catalog: &Catalog,
    game_id: GameId,
    preset_id: PresetId,
) -> Result<(&Game, &Preset), AppError> {
    let game = catalog
        .game(game_id)
        .ok_or(AppError::GameNotFound(game_id))?;
    let preset = catalog
        .preset(preset_id)
        .ok_or(AppError::PresetNotFound(preset_id))?;
    Ok((game, preset))
}

#[cfg(test)]
pub(super) mod tests {
    use std::{
        collections::BTreeMap,
        sync::{
            atomic::{AtomicU32, Ordering},
            Arc,
        },
    };

    use super::*;
    use crate::{
        application::{CatalogService, LiveSkip},
        backends::{GamescopeBackend, VkBasaltBackend},
        domain::{
            CompatibilityIssue, CompatibilityIssueCode, ExecutionOutcome, GeneratedFile, ShaderId,
        },
        error::AppErrorDto,
        infrastructure::{JsonCatalogRepository, LocalExecutionEngine, LocalShaderLibrary},
        test_support::{
            context, game, shader, single_effect_catalog, wait_until, ContextBuilder,
            CountingEngine, FakeBackend, FakeCall, GAMESCOPE_PROGRAM,
        },
    };

    /// A catalog saved in a temporary directory and a service over it whose
    /// engine starts nothing. The tests of the service's three features (this
    /// file, `live_update.rs` and `in_game_changes.rs`) are built on it.
    pub(crate) struct Harness {
        pub(crate) directory: tempfile::TempDir,
        pub(crate) repository: Arc<JsonCatalogRepository>,
        pub(crate) lifecycle: Arc<ApplicationLifecycle>,
        pub(crate) context: SystemContext,
        /// The catalog as first saved.
        pub(crate) catalog: Catalog,
        pub(crate) engine: Arc<CountingEngine>,
        pub(crate) service: PostProcessingService,
    }

    impl Harness {
        /// Saves `catalog` in a new temporary directory, on the system
        /// `installed` describes. The programs and shader files the catalog
        /// names are declared to exist, and every directory Basalto or a
        /// backend writes to is inside the temporary one.
        pub(crate) fn new(
            catalog: Catalog,
            installed: ContextBuilder,
            backends: Vec<Box<dyn PostProcessingBackend>>,
        ) -> Self {
            let directory = tempfile::tempdir().unwrap();
            let repository = Arc::new(JsonCatalogRepository::new(
                directory.path().join("catalog.json"),
            ));
            repository.save(&catalog).unwrap();
            let programs = catalog.games.iter().map(|game| game.program().into());
            let sources = catalog
                .shaders
                .iter()
                .map(|shader| shader.source_path.clone());
            let context = SystemContext {
                user_data_directory: directory.path().join("share"),
                home_directory: Some(directory.path().join("home")),
                ..installed
                    .application_data(directory.path().join("app-data"))
                    .existing(programs.chain(sources))
                    .build()
            };
            let lifecycle = Arc::new(ApplicationLifecycle::default());
            let engine = Arc::new(CountingEngine::default());
            let service = PostProcessingService::new(
                repository.clone(),
                Arc::new(BackendRegistry::new(backends)),
                context.clone(),
                engine.clone(),
                lifecycle.clone(),
            );
            Self {
                directory,
                repository,
                lifecycle,
                context,
                catalog,
                engine,
                service,
            }
        }

        /// Another service over the same catalog, system and lifecycle, with
        /// its own backends and engine.
        pub(crate) fn service_with(
            &self,
            backends: Vec<Box<dyn PostProcessingBackend>>,
            engine: Arc<dyn ExecutionEngine>,
        ) -> PostProcessingService {
            PostProcessingService::new(
                self.repository.clone(),
                Arc::new(BackendRegistry::new(backends)),
                self.context.clone(),
                engine,
                self.lifecycle.clone(),
            )
        }

        /// The first game of the catalog.
        pub(crate) fn game_id(&self) -> GameId {
            self.catalog.games[0].id
        }

        /// The first preset of the catalog.
        pub(crate) fn preset_id(&self) -> PresetId {
            self.catalog.presets[0].id
        }

        /// The first preset with its first effect switched off: an edit of it,
        /// or what a game shows after the effect was switched off in it.
        pub(crate) fn switched_off(&self) -> Preset {
            let mut preset = self.catalog.presets[0].clone();
            preset.effects[0].enabled = false;
            preset
        }

        /// Saves the first catalog with `change` made to it; returns what was saved.
        pub(crate) fn save(&self, change: impl FnOnce(&mut Catalog)) -> Catalog {
            let mut catalog = self.catalog.clone();
            change(&mut catalog);
            self.repository.save(&catalog).unwrap();
            catalog
        }

        /// Launches the first game with the first preset, accepting warnings.
        pub(crate) fn launch(&self) -> Result<ApplyResult, AppError> {
            self.service.apply(ApplyRequest {
                game_id: self.game_id(),
                preset_id: self.preset_id(),
                backend_preference: None,
                allow_partial: true,
            })
        }

        /// How many launches the engine was asked for.
        pub(crate) fn launches(&self) -> u32 {
            self.engine.launches.load(Ordering::SeqCst)
        }

        /// The plans whose files the engine was asked to write, in order.
        pub(crate) fn published(&self) -> Vec<PreparedExecution> {
            self.engine.published.lock().unwrap().clone()
        }
    }

    /// The usual scenario: one game, "Running game", assigned the preset
    /// "Demo" of one effect, "Vignette", with `backend` alone in the registry.
    pub(crate) fn one_game(backend: &FakeBackend) -> Harness {
        Harness::new(
            single_effect_catalog(
                game("/games/demo").name("Running game"),
                shader("/effects/vignette.fx").name("Vignette").build(),
            ),
            context(),
            vec![backend.boxed()],
        )
    }

    struct GuardCheckingEngine {
        catalog: CatalogService,
        game: Game,
        shader_id: ShaderId,
        preset_id: PresetId,
        calls: AtomicU32,
    }

    impl ExecutionEngine for GuardCheckingEngine {
        fn publish_files(&self, _execution: &PreparedExecution) -> Result<(), String> {
            unreachable!("launch tests do not publish live updates")
        }

        fn execute(&self, _execution: &PreparedExecution) -> Result<ExecutionOutcome, String> {
            // These calls happen after preparation, while execution is active.
            // A released guard or a separate service lock would allow mutation.
            assert!(matches!(
                self.catalog.save_game(self.game.clone()),
                Err(AppError::Conflict(_))
            ));
            assert!(matches!(
                self.catalog.delete_shader(self.shader_id),
                Err(AppError::Conflict(_))
            ));
            assert!(matches!(
                self.catalog.delete_preset(self.preset_id),
                Err(AppError::Conflict(_))
            ));
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(ExecutionOutcome {
                process_id: 42,
                stdout_log_path: "/logs/out".into(),
                stderr_log_path: "/logs/err".into(),
            })
        }
    }

    #[test]
    fn apply_holds_the_shared_guard_through_execution() {
        let backend = FakeBackend::new("fake");
        let h = one_game(&backend);
        let game = h.catalog.games[0].clone();
        let (game_id, preset_id) = (h.game_id(), h.preset_id());
        let engine = Arc::new(GuardCheckingEngine {
            catalog: CatalogService::new(
                h.repository.clone(),
                Arc::new(LocalShaderLibrary::new(h.directory.path().join("library"))),
                h.lifecycle.clone(),
            ),
            game: game.clone(),
            shader_id: h.catalog.shaders[0].id,
            preset_id,
            calls: AtomicU32::new(0),
        });
        let service = h.service_with(vec![backend.boxed()], engine.clone());
        let prepare = PrepareRequest {
            game_id,
            preset_id,
            backend_preference: None,
        };
        let apply = ApplyRequest {
            game_id,
            preset_id,
            backend_preference: None,
            allow_partial: false,
        };
        let evaluate = EvaluateRequest {
            game_id,
            preset_id,
            backend_id: backend.id(),
        };
        {
            let _guard = h.lifecycle.begin().unwrap();
            assert!(matches!(
                service.prepare(prepare.clone()),
                Err(AppError::Conflict(_))
            ));
            assert!(matches!(
                service.apply(apply.clone()),
                Err(AppError::Conflict(_))
            ));
            assert!(matches!(
                service.evaluate(evaluate.clone()),
                Err(AppError::Conflict(_))
            ));
        }
        service.apply(apply.clone()).unwrap();
        assert_eq!(engine.calls.load(Ordering::SeqCst), 1);
        engine.catalog.save_game(game).unwrap(); // Guard was released after launch.
        service.prepare(prepare).unwrap();
        service.evaluate(evaluate).unwrap();
        service.apply(apply).unwrap();
        assert_eq!(engine.calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn partial_compatibility_requires_explicit_confirmation() {
        let backend = FakeBackend::new("fake").issues(vec![CompatibilityIssue::warning(
            CompatibilityIssueCode::ExecutionEnvironmentUnsupported,
            "The rendering path could not be confirmed.",
        )]);
        let h = one_game(&backend);
        let request = ApplyRequest {
            game_id: h.game_id(),
            preset_id: h.preset_id(),
            backend_preference: None,
            allow_partial: false,
        };

        assert!(matches!(
            h.service.apply(request.clone()),
            Err(AppError::PartialConfirmationRequired)
        ));
        assert_eq!(h.launches(), 0);

        let launched = h
            .service
            .apply(ApplyRequest {
                allow_partial: true,
                ..request
            })
            .unwrap();
        assert_eq!(launched.process_id, 42);
        assert_eq!(launched.compatibility.level, CompatibilityLevel::Partial);
        assert_eq!(h.launches(), 1);
    }

    #[test]
    fn the_request_s_backend_preference_overrides_the_game_s_and_the_plan_is_that_backend_s() {
        let preferred = FakeBackend::new("preferred");
        let requested = FakeBackend::new("requested")
            .environment([("FAKE_EFFECTS", "on")])
            .files(["first.conf", "second.conf"]);
        let h = Harness::new(
            single_effect_catalog(
                game("/games/demo")
                    .arguments(["--safe"])
                    .backend(BackendPreference::Specific(preferred.id())),
                shader("/effects/vignette.fx").build(),
            ),
            context(),
            vec![preferred.boxed(), requested.boxed()],
        );
        let prepare = |backend_preference| {
            h.service
                .prepare(PrepareRequest {
                    game_id: h.game_id(),
                    preset_id: h.preset_id(),
                    backend_preference,
                })
                .unwrap()
                .execution
        };

        assert_eq!(prepare(None).backend_id, preferred.id());
        let plan = prepare(Some(BackendPreference::Specific(requested.id())));

        let directory = requested.directory(&h.context, h.game_id());
        let file = |name: &str| GeneratedFile {
            path: directory.join(name),
            contents: format!("{}\n", h.preset_id()),
        };
        assert_eq!(
            plan,
            PreparedExecution {
                backend_id: requested.id(),
                program: "/games/demo".into(),
                arguments: vec!["--safe".into()],
                working_directory: None,
                environment: BTreeMap::from([("FAKE_EFFECTS".into(), "on".into())]),
                generated_files: vec![file("first.conf"), file("second.conf")],
                file_copies: vec![],
            }
        );
        // A plan is only shown: nothing was written or started.
        assert!(h.published().is_empty());
        assert_eq!(h.launches(), 0);
    }

    /// The menu is what a backend with an in-game overlay lets the user pick
    /// from. It is composed here, the same for every backend.
    #[test]
    fn the_in_game_menu_has_every_preset_with_the_applied_one_as_applied_and_the_shown_library() {
        let backend = FakeBackend::new("fake").live_updates();
        let (zoom, hidden, blur) = (
            shader("/effects/zoom.fx").name("Zoom").build(),
            shader("/effects/hidden.fx").name("Hidden").build(),
            shader("/effects/blur.fx").name("blur").build(),
        );
        let mut catalog = single_effect_catalog(game("/games/demo"), zoom.clone());
        let other = Preset {
            id: PresetId::new(),
            name: "Other".into(),
            effects: vec![],
        };
        catalog.presets.push(other.clone());
        catalog.shaders.extend([hidden.clone(), blur.clone()]);
        catalog.hidden_shader_ids = vec![hidden.id];
        let h = Harness::new(catalog, context(), vec![backend.boxed()]);
        // An edit of the assigned preset that is not saved.
        let mut draft = h.catalog.presets[0].clone();
        draft.effects[0].enabled = false;

        h.service.apply_preset_draft_live(draft.clone()).unwrap();

        let offered: Vec<_> = backend
            .calls()
            .into_iter()
            .filter(|call| matches!(call, FakeCall::OfferInGame { .. }))
            .collect();
        assert_eq!(
            offered,
            [FakeCall::OfferInGame {
                game: h.game_id(),
                // In catalog order, the edit in place of the saved preset.
                presets: vec![draft, other],
                // Without the hidden shader; by name, whatever the letter case.
                library: vec![blur.id, zoom.id],
            }]
        );
    }

    /// Catalogs written before 2026-10-28 may hold games registered from Steam
    /// (`steam -applaunch`, a Proton compatibility layer) that chose the
    /// `proton-reshade` backend, which Basalto no longer includes. They load
    /// unchanged; such a game is reported as naming a backend that is not
    /// there, and never stops the other games.
    #[test]
    fn a_game_whose_chosen_backend_was_removed_is_reported_and_does_not_stop_the_others() {
        let (removed, native) = (GameId::new(), GameId::new());
        let (shader_id, preset_id) = (ShaderId::new(), PresetId::new());
        let stored = format!(
            r#"{{ "schemaVersion": 1,
                "games": [
                    {{ "id": "{removed}", "name": "Steam Proton game",
                        "launchTarget": {{ "kind": "command", "program": "/usr/bin/steam",
                            "arguments": ["-applaunch", "42"],
                            "workingDirectory": "/games/steamapps/common/Demo" }},
                        "executionEnvironment": {{ "kind": "compatibilityLayer",
                            "runtime": "Steam Proton",
                            "prefix": "/games/steamapps/compatdata/42/pfx" }},
                        "graphicsApi": "direct3d",
                        "backendPreference": {{ "kind": "specific", "backendId": "proton-reshade" }},
                        "assignedPresetId": "{preset_id}" }},
                    {{ "id": "{native}", "name": "Native game",
                        "launchTarget": {{ "kind": "command", "program": "/bin/true", "arguments": [] }},
                        "executionEnvironment": {{ "kind": "native" }}, "graphicsApi": "vulkan",
                        "backendPreference": {{ "kind": "automatic" }},
                        "assignedPresetId": "{preset_id}" }}
                ],
                "shaders": [{{ "id": "{shader_id}", "name": "Demo",
                    "sourcePath": "/effects/demo.fx", "format": "reshadeFx" }}],
                "presets": [{{ "id": "{preset_id}", "name": "Demo",
                    "effects": [{{ "shaderId": "{shader_id}", "enabled": true }}] }}] }}"#
        );
        let backend = FakeBackend::new("remaining");
        let h = Harness::new(
            serde_json::from_str(&stored).unwrap(),
            context().existing(["/games/steamapps/common/Demo"]),
            vec![backend.boxed()],
        );
        // The file as the earlier version wrote it.
        std::fs::write(h.repository.path(), stored).unwrap();
        assert_eq!(h.repository.load().unwrap(), h.catalog);
        let removed_id = BackendId::new("proton-reshade").unwrap();
        assert_eq!(
            h.catalog.games[0].backend_preference,
            BackendPreference::Specific(removed_id.clone())
        );
        let ids: Vec<_> = h
            .service
            .backends()
            .into_iter()
            .map(|item| item.id)
            .collect();
        assert!(!ids.contains(&removed_id));

        // The game that chose the removed backend: "backend not found", no launch.
        let not_found = |error: AppError| {
            let dto = AppErrorDto::from(error);
            assert_eq!(dto.code, "backend_not_found");
            assert_eq!(dto.message, "backend proton-reshade was not found");
        };
        let prepare = |game_id| {
            h.service.prepare(PrepareRequest {
                game_id,
                preset_id,
                backend_preference: None,
            })
        };
        not_found(prepare(removed).unwrap_err());
        not_found(
            h.service
                .apply(ApplyRequest {
                    game_id: removed,
                    preset_id,
                    backend_preference: None,
                    allow_partial: true,
                })
                .unwrap_err(),
        );
        let evaluate = |backend_id| {
            h.service.evaluate(EvaluateRequest {
                game_id: removed,
                preset_id,
                backend_id,
            })
        };
        not_found(evaluate(removed_id).unwrap_err());
        assert_eq!(h.launches(), 0, "nothing is launched");
        // The game can still be evaluated against a backend that remains, and
        // has no in-game changes to read or discard.
        assert_eq!(
            evaluate(backend.id()).unwrap().level,
            CompatibilityLevel::Supported
        );
        assert_eq!(h.service.in_game_changes(removed).unwrap(), None);
        h.service.discard_in_game_changes(removed).unwrap();

        // Saving the shared preset still reaches the native game and names the other.
        let live = h.service.apply_live(preset_id).unwrap();
        assert!(
            live.games.is_empty(),
            "no backend here updates running games"
        );
        assert_eq!(
            live.skipped,
            [LiveSkip {
                game: "Steam Proton game".into(),
                reason: "backend proton-reshade was not found".into(),
            }]
        );
        let published = h.published();
        assert_eq!(published.len(), 1);
        assert_eq!(published[0].program, PathBuf::from("/bin/true"));
        prepare(native).unwrap();

        // The stored choice is kept as written; the user can change it.
        assert_eq!(h.repository.load().unwrap(), h.catalog);
    }

    /// The two built-in adapters behind one service: for the same game and
    /// preset, each returns the plan of its own mechanism.
    #[test]
    fn with_the_real_adapters_the_same_service_prepares_two_distinct_backend_mechanics() {
        let h = Harness::new(
            single_effect_catalog(
                game("/games/demo")
                    .name("Controlled Vulkan application")
                    .arguments(["--safe"]),
                shader("/library/demo.fx").build(),
            ),
            context().system_vkbasalt().gamescope(),
            vec![Box::new(VkBasaltBackend), Box::new(GamescopeBackend)],
        );
        let prepare_with = |backend: &dyn PostProcessingBackend| {
            let prepared = h
                .service
                .prepare(PrepareRequest {
                    game_id: h.game_id(),
                    preset_id: h.preset_id(),
                    backend_preference: Some(BackendPreference::Specific(backend.id())),
                })
                .unwrap();
            assert_eq!(prepared.compatibility.level, CompatibilityLevel::Supported);
            // The service returns the adapter's plan as the adapter made it.
            let plan = backend.prepare(
                &h.context,
                &h.catalog.games[0],
                &h.catalog.presets[0],
                &h.catalog.shaders,
            );
            assert_eq!(Ok(&prepared.execution), plan.as_ref());
            prepared.execution
        };
        let vkbasalt = prepare_with(&VkBasaltBackend);
        let gamescope = prepare_with(&GamescopeBackend);

        // vkBasalt: the game's own command, with an environment that enables
        // the layer and one generated configuration file.
        assert_eq!(vkbasalt.program, PathBuf::from("/games/demo"));
        assert_eq!(vkbasalt.arguments, ["--safe"]);
        assert!(!vkbasalt.environment.is_empty());
        assert_eq!(vkbasalt.generated_files.len(), 1);
        assert_eq!(vkbasalt.file_copies.len(), 0);

        // Gamescope: its own program wrapping the game's command, with the
        // effect file copied where it looks for effects.
        assert_eq!(gamescope.program, PathBuf::from(GAMESCOPE_PROGRAM));
        assert_eq!(&gamescope.arguments[2..], ["--", "/games/demo", "--safe"]);
        assert!(gamescope.environment.is_empty());
        assert_eq!(gamescope.generated_files.len(), 0);
        assert_eq!(gamescope.file_copies.len(), 1);
    }

    /// The whole launch with nothing replaced: the vkBasalt adapter plans it,
    /// the local engine writes its configuration file and starts a real process.
    #[test]
    fn the_real_vkbasalt_adapter_and_execution_engine_launch_a_process() {
        let effects = tempfile::tempdir().unwrap();
        let shader_path = effects.path().join("effect.fx");
        std::fs::write(&shader_path, "technique Demo {}\n").unwrap();
        let h = Harness::new(
            single_effect_catalog(
                game("/bin/true").name("Safe process"),
                shader(shader_path).build(),
            ),
            context().system_vkbasalt(),
            vec![],
        );
        let engine = Arc::new(LocalExecutionEngine::new(
            VkBasaltBackend.managed_output_roots(&h.context),
            h.context.application_data_directory.join("logs/launches"),
        ));
        let service = h.service_with(vec![Box::new(VkBasaltBackend)], engine);

        let result = service
            .apply(ApplyRequest {
                game_id: h.game_id(),
                preset_id: h.preset_id(),
                backend_preference: None,
                allow_partial: false,
            })
            .unwrap();

        assert!(result.process_id > 0);
        assert!(result.stdout_log_path.is_file());
        assert!(result.stderr_log_path.is_file());
        assert_eq!(result.backend_id, VkBasaltBackend.id());
        // `/bin/true` ends at once; the service reports how, for the Launch panel.
        wait_until("the launched process to end", || {
            matches!(
                service.launch_status(result.process_id),
                LaunchStatus::Exited(_)
            )
        });
        match service.launch_status(result.process_id) {
            LaunchStatus::Exited(exit) => assert_eq!(exit.code, Some(0)),
            other => panic!("expected an exit, got {other:?}"),
        }
        let generated = h
            .context
            .application_data_directory
            .join("generated/vkbasalt")
            .join(h.game_id().to_string())
            .join("vkBasalt.conf");
        let contents = std::fs::read_to_string(generated).unwrap();
        assert!(contents.contains("effects = shader_"));
        assert!(!contents.contains("technique"));
    }
}
