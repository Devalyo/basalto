use crate::{
    domain::{
        BackendAvailability, BackendDescriptor, BackendDetection, BackendId, BackendPreference,
        CompatibilityIssueCode, CompatibilityResult, CompatibilitySeverity, Game,
        PostProcessingBackend, Preset, Shader, SystemContext,
    },
    error::AppError,
};

use super::compatibility;

pub struct BackendRegistry {
    backends: Vec<Box<dyn PostProcessingBackend>>,
}

pub struct ResolvedBackend<'a> {
    pub backend: &'a dyn PostProcessingBackend,
    /// The inspection that found the backend available. A caller that needs
    /// another of its answers reads it here and does not inspect again.
    pub detection: BackendDetection,
    pub compatibility: CompatibilityResult,
}

impl BackendRegistry {
    pub fn new(backends: Vec<Box<dyn PostProcessingBackend>>) -> Self {
        Self { backends }
    }

    /// What the interface shows for every backend, in registration order. Each
    /// backend inspects the system once.
    pub fn descriptors(&self, context: &SystemContext) -> Vec<BackendDescriptor> {
        self.backends
            .iter()
            .map(|backend| {
                let detection = backend.detection(context);
                BackendDescriptor {
                    id: backend.id(),
                    name: backend.name().into(),
                    role: backend.role(),
                    capabilities: backend.capabilities(),
                    availability: detection.availability,
                    detected_path: detection.detected_path,
                    live_updates: detection.live_updates,
                    in_game_overlay: detection.in_game_overlay,
                    managed_build: detection.managed_build,
                }
            })
            .collect()
    }

    pub fn backend(&self, id: &BackendId) -> Option<&dyn PostProcessingBackend> {
        self.backends
            .iter()
            .find(|backend| &backend.id() == id)
            .map(|backend| backend.as_ref())
    }

    pub fn managed_output_roots(&self, context: &SystemContext) -> Vec<std::path::PathBuf> {
        let mut roots: Vec<_> = self
            .backends
            .iter()
            .flat_map(|backend| backend.managed_output_roots(context))
            .collect();
        roots.sort();
        roots.dedup();
        roots
    }

    pub fn resolve<'a>(
        &'a self,
        context: &SystemContext,
        preference: &BackendPreference,
        game: &Game,
        preset: &Preset,
        shaders: &[Shader],
    ) -> Result<ResolvedBackend<'a>, AppError> {
        self.resolve_with(context, preference, game, preset, shaders, false)
    }

    /// Like `resolve`, for rewriting the files of a game without starting it (the
    /// game may be running or idle): a preset with no enabled effects is accepted,
    /// because its files turn the effects off.
    pub fn resolve_for_files<'a>(
        &'a self,
        context: &SystemContext,
        preference: &BackendPreference,
        game: &Game,
        preset: &Preset,
        shaders: &[Shader],
    ) -> Result<ResolvedBackend<'a>, AppError> {
        self.resolve_with(context, preference, game, preset, shaders, true)
    }

    fn resolve_with<'a>(
        &'a self,
        context: &SystemContext,
        preference: &BackendPreference,
        game: &Game,
        preset: &Preset,
        shaders: &[Shader],
        allow_no_effects: bool,
    ) -> Result<ResolvedBackend<'a>, AppError> {
        let blocking = |compatibility: &CompatibilityResult| -> Vec<String> {
            compatibility
                .issues
                .iter()
                .filter(|issue| issue.severity == CompatibilitySeverity::Error)
                .filter(|issue| {
                    !(allow_no_effects && issue.code == CompatibilityIssueCode::NoEnabledEffects)
                })
                .map(|issue| issue.message.clone())
                .collect()
        };
        match preference {
            BackendPreference::Specific(id) => {
                let backend = self
                    .backend(id)
                    .ok_or_else(|| AppError::BackendNotFound(id.clone()))?;
                let detection = backend.detection(context);
                if let BackendAvailability::Unavailable { reason } = &detection.availability {
                    return Err(AppError::BackendUnavailable(id.clone(), reason.clone()));
                }
                let compatibility =
                    compatibility::evaluate(backend, context, game, preset, shaders);
                let reasons = blocking(&compatibility);
                if !reasons.is_empty() {
                    return Err(AppError::Incompatible(
                        id.clone(),
                        format!("{} can't run this: {}", backend.name(), reasons.join(" ")),
                    ));
                }
                Ok(ResolvedBackend {
                    backend,
                    detection,
                    compatibility,
                })
            }
            BackendPreference::Automatic => {
                let mut best: Option<ResolvedBackend<'a>> = None;
                for backend in &self.backends {
                    let detection = backend.detection(context);
                    if !detection.availability.is_available() {
                        continue;
                    }
                    let compatibility =
                        compatibility::evaluate(backend.as_ref(), context, game, preset, shaders);
                    if !blocking(&compatibility).is_empty() {
                        continue;
                    }
                    let replace = best
                        .as_ref()
                        .map(|current| compatibility.level > current.compatibility.level)
                        .unwrap_or(true);
                    if replace {
                        best = Some(ResolvedBackend {
                            backend: backend.as_ref(),
                            detection,
                            compatibility,
                        });
                    }
                }
                best.ok_or(AppError::NoCompatibleBackend)
            }
        }
    }

    /// The compatibility of `preset` with `game` through one backend, whether or
    /// not that backend is available.
    pub fn evaluate(
        &self,
        context: &SystemContext,
        backend_id: &BackendId,
        game: &Game,
        preset: &Preset,
        shaders: &[Shader],
    ) -> Result<CompatibilityResult, AppError> {
        let backend = self
            .backend(backend_id)
            .ok_or_else(|| AppError::BackendNotFound(backend_id.clone()))?;
        Ok(compatibility::evaluate(
            backend, context, game, preset, shaders,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        backends::{GamescopeBackend, VkBasaltBackend},
        domain::{
            BackendCapabilities, CompatibilityIssue, CompatibilityLevel, GraphicsApi,
            InGameOverlay, ShaderRequirements,
        },
        test_support::{
            context, enable_managed_vkbasalt, every_capability, game, preset, shader, FakeBackend,
            GAMESCOPE_PROGRAM,
        },
    };
    use CompatibilityIssueCode as Code;
    use CompatibilitySeverity::{Error, Warning};

    // The rules of the registry are tested with fake backends, whose answers
    // each test sets. The two tests named after the real adapters, at the end,
    // run the built-in ones through the same code.

    /// A registry of these fake backends, in this order.
    fn registry<const N: usize>(backends: [&FakeBackend; N]) -> BackendRegistry {
        BackendRegistry::new(backends.iter().map(|backend| backend.boxed()).collect())
    }

    fn id(value: &str) -> BackendId {
        BackendId::new(value).unwrap()
    }

    /// A backend whose own mechanism raises a warning: usable, partially.
    fn doubtful(id: &str) -> FakeBackend {
        FakeBackend::new(id).issues(vec![CompatibilityIssue::warning(
            Code::ExecutionEnvironmentUnsupported,
            "The rendering path could not be confirmed.",
        )])
    }

    /// A backend whose own mechanism refuses every game.
    fn refusing(id: &str) -> FakeBackend {
        FakeBackend::new(id).issues(vec![CompatibilityIssue::error(
            Code::ExecutionEnvironmentUnsupported,
            "This game cannot be reached.",
        )])
    }

    /// A backend that is not installed.
    fn absent(id: &str) -> FakeBackend {
        FakeBackend::new(id).detection(BackendDetection::unavailable("not installed"))
    }

    /// A game, a one-effect preset and its shader, on a system where the
    /// game's program and the shader's file exist.
    struct Request {
        context: SystemContext,
        game: Game,
        preset: Preset,
        shaders: Vec<Shader>,
    }

    fn request() -> Request {
        let shaders = vec![shader("/effects/test.fx").build()];
        Request {
            context: context()
                .existing(["/games/demo", "/effects/test.fx"])
                .build(),
            game: game("/games/demo").build(),
            preset: preset([shaders[0].id]),
            shaders,
        }
    }

    impl Request {
        fn resolve<'a>(
            &self,
            registry: &'a BackendRegistry,
            preference: &BackendPreference,
        ) -> Result<ResolvedBackend<'a>, AppError> {
            registry.resolve(
                &self.context,
                preference,
                &self.game,
                &self.preset,
                &self.shaders,
            )
        }

        /// The backend automatic selection resolves to.
        fn automatic(&self, registry: &BackendRegistry) -> Result<BackendId, AppError> {
            self.resolve(registry, &BackendPreference::Automatic)
                .map(|resolved| resolved.backend.id())
        }

        fn evaluate(&self, registry: &BackendRegistry, backend: &str) -> CompatibilityResult {
            registry
                .evaluate(
                    &self.context,
                    &id(backend),
                    &self.game,
                    &self.preset,
                    &self.shaders,
                )
                .unwrap()
        }
    }

    /// The code and severity of each issue, in the order of the result.
    fn found(result: &CompatibilityResult) -> Vec<(CompatibilityIssueCode, CompatibilitySeverity)> {
        result
            .issues
            .iter()
            .map(|issue| (issue.code, issue.severity))
            .collect()
    }

    fn depth_requirement() -> ShaderRequirements {
        ShaderRequirements {
            depth_buffer: true,
            ..ShaderRequirements::default()
        }
    }

    #[test]
    fn automatic_resolution_prefers_the_backend_with_the_better_compatibility() {
        let request = request();
        // Registered first, but only partially compatible.
        let registry = registry([&doubtful("doubtful"), &FakeBackend::new("clean")]);

        let resolved = request
            .resolve(&registry, &BackendPreference::Automatic)
            .unwrap();

        assert_eq!(resolved.backend.id(), id("clean"));
        assert_eq!(resolved.compatibility.level, CompatibilityLevel::Supported);
    }

    #[test]
    fn automatic_resolution_keeps_the_first_registered_backend_on_a_tie() {
        let request = request();
        for (first, second) in [
            (FakeBackend::new("first"), FakeBackend::new("second")),
            (doubtful("first"), doubtful("second")),
        ] {
            assert_eq!(
                request.automatic(&registry([&first, &second])).unwrap(),
                id("first")
            );
            assert_eq!(
                request.automatic(&registry([&second, &first])).unwrap(),
                id("second")
            );
        }
    }

    #[test]
    fn automatic_resolution_skips_unavailable_and_incompatible_backends() {
        let request = request();
        let (absent, refusing) = (absent("absent"), refusing("refusing"));

        // A partially compatible backend is chosen over those two.
        assert_eq!(
            request
                .automatic(&registry([&absent, &refusing, &doubtful("usable")]))
                .unwrap(),
            id("usable")
        );
        assert!(matches!(
            request.automatic(&registry([&absent, &refusing])),
            Err(AppError::NoCompatibleBackend)
        ));
        assert!(matches!(
            request.automatic(&registry([])),
            Err(AppError::NoCompatibleBackend)
        ));
    }

    #[test]
    fn a_specific_backend_is_resolved_whatever_the_others_offer() {
        let request = request();
        let detection = BackendDetection::available().with_detected_path("/opt/doubtful");
        let registry = registry([
            &FakeBackend::new("clean"),
            &doubtful("doubtful").detection(detection.clone()),
        ]);

        let resolved = request
            .resolve(&registry, &BackendPreference::Specific(id("doubtful")))
            .unwrap();

        // Its warning does not stop the resolution; the caller decides.
        assert_eq!(resolved.backend.id(), id("doubtful"));
        assert_eq!(resolved.compatibility.level, CompatibilityLevel::Partial);
        // The inspection that found it available is handed on.
        assert_eq!(resolved.detection, detection);
    }

    #[test]
    fn a_specific_backend_that_cannot_be_used_is_an_error_that_says_why() {
        let request = request();
        // A usable backend is registered too: there is no fallback to it.
        let registry = registry([
            &absent("absent"),
            &refusing("refusing"),
            &FakeBackend::new("clean"),
        ]);
        let refusal = |backend: &str| {
            request
                .resolve(&registry, &BackendPreference::Specific(id(backend)))
                .err()
                .expect("the backend is not resolved")
        };

        assert!(matches!(
            refusal("unknown"),
            AppError::BackendNotFound(backend) if backend == id("unknown")
        ));
        assert!(matches!(
            refusal("absent"),
            AppError::BackendUnavailable(backend, reason)
                if backend == id("absent") && reason == "not installed"
        ));
        assert!(matches!(
            refusal("refusing"),
            AppError::Incompatible(backend, message)
                if backend == id("refusing")
                    && message == "Fake backend can't run this: This game cannot be reached."
        ));
    }

    #[test]
    fn only_a_resolution_for_files_accepts_a_preset_with_no_enabled_effect() {
        let mut request = request();
        request.preset.effects[0].enabled = false;
        let for_files = |registry: &BackendRegistry, preference: &BackendPreference| {
            registry
                .resolve_for_files(
                    &request.context,
                    preference,
                    &request.game,
                    &request.preset,
                    &request.shaders,
                )
                .map(|resolved| resolved.backend.id())
        };
        let usable = registry([&FakeBackend::new("fake")]);

        for preference in [
            BackendPreference::Automatic,
            BackendPreference::Specific(id("fake")),
        ] {
            // A launch needs an effect to apply.
            assert!(request.resolve(&usable, &preference).is_err());
            // Files written with none turn the effects off.
            assert_eq!(for_files(&usable, &preference).unwrap(), id("fake"));
        }
        // Every other blocking issue still blocks.
        assert!(matches!(
            for_files(
                &registry([&refusing("refusing")]),
                &BackendPreference::Automatic
            ),
            Err(AppError::NoCompatibleBackend)
        ));
    }

    #[test]
    fn a_missing_shader_source_makes_a_backend_incompatible() {
        let mut request = request();
        request.context = context().existing(["/games/demo"]).build();
        let registry = registry([&FakeBackend::new("fake")]);

        let result = request.evaluate(&registry, "fake");

        assert_eq!(result.level, CompatibilityLevel::Unsupported);
        assert_eq!(found(&result), [(Code::ShaderSourceMissing, Error)]);
        assert!(matches!(
            request.automatic(&registry),
            Err(AppError::NoCompatibleBackend)
        ));
        assert!(matches!(
            request.resolve(&registry, &BackendPreference::Specific(id("fake"))),
            Err(AppError::Incompatible(backend, message))
                if backend == id("fake") && message.contains(" can't run this: ")
        ));
    }

    #[test]
    fn missing_launch_and_dependency_paths_are_reported_for_any_backend() {
        let shaders = vec![shader("/library/effect.fx")
            .name("Missing dependencies")
            .includes(&["/missing/includes"])
            .textures(&["/missing/textures"])
            .build()];
        let request = Request {
            context: context().existing(["/library/effect.fx"]).build(),
            game: game("/missing/game")
                .working_directory("/missing/work")
                .build(),
            preset: preset([shaders[0].id]),
            shaders,
        };

        let result = request.evaluate(&registry([&FakeBackend::new("fake")]), "fake");

        assert_eq!(
            found(&result),
            [
                (Code::LaunchProgramMissing, Error),
                (Code::WorkingDirectoryMissing, Error),
                (Code::IncludePathMissing, Error),
                (Code::TexturePathMissing, Error),
            ]
        );
    }

    #[test]
    fn an_evaluation_lists_declared_limits_then_the_backend_s_own_issues_then_missing_paths() {
        let shaders = vec![shader("/missing/Depth.fx")
            .requirements(depth_requirement())
            .build()];
        let request = Request {
            context: context().existing(["/games/demo"]).build(),
            game: game("/games/demo").build(),
            preset: preset([shaders[0].id]),
            shaders,
        };
        let backend = FakeBackend::new("fake")
            .capabilities(BackendCapabilities {
                depth_buffer: false,
                ..every_capability()
            })
            .issues(vec![
                CompatibilityIssue::error(Code::BackendConfigurationUnsupported, "Its own rule."),
                CompatibilityIssue::warning(Code::IncludesUnsupported, "Its own doubt."),
            ]);

        let result = request.evaluate(&registry([&backend]), "fake");

        assert_eq!(
            found(&result),
            [
                // Declared: the backend has no access to depth data.
                (Code::DepthBufferUnsupported, Error),
                // The backend's own issues, in the order it gave them.
                (Code::BackendConfigurationUnsupported, Error),
                (Code::IncludesUnsupported, Warning),
                // Paths: the shader's source does not exist.
                (Code::ShaderSourceMissing, Error),
            ]
        );
        assert_eq!(result.level, CompatibilityLevel::Unsupported);
    }

    #[test]
    fn a_backend_is_evaluated_whether_or_not_it_is_available_but_must_be_registered() {
        let request = request();
        let registry = registry([&absent("absent")]);

        assert_eq!(
            request.evaluate(&registry, "absent").level,
            CompatibilityLevel::Supported
        );
        assert!(matches!(
            registry.evaluate(
                &request.context,
                &id("unknown"),
                &request.game,
                &request.preset,
                &request.shaders,
            ),
            Err(AppError::BackendNotFound(backend)) if backend == id("unknown")
        ));
    }

    #[test]
    fn descriptors_copy_what_each_backend_declares_and_what_its_detection_found() {
        let limited = BackendCapabilities {
            max_effects: Some(2),
            depth_buffer: false,
            ..every_capability()
        };
        let overlay = InGameOverlay {
            toggle_key: "F9".into(),
        };
        let found = BackendDetection {
            live_updates: true,
            in_game_overlay: Some(overlay.clone()),
            managed_build: true,
            ..BackendDetection::available().with_detected_path("/opt/first/layer.json")
        };
        let first = FakeBackend::new("first")
            .capabilities(limited.clone())
            .detection(found);
        let registry = registry([&first, &absent("second")]);

        let descriptors = registry.descriptors(&SystemContext::default());

        // In registration order.
        assert_eq!(
            descriptors,
            [
                BackendDescriptor {
                    id: id("first"),
                    name: FakeBackend::NAME.into(),
                    role: first.role(),
                    capabilities: limited,
                    availability: BackendAvailability::Available,
                    detected_path: Some("/opt/first/layer.json".into()),
                    live_updates: true,
                    in_game_overlay: Some(overlay),
                    managed_build: true,
                },
                BackendDescriptor {
                    id: id("second"),
                    name: FakeBackend::NAME.into(),
                    role: first.role(),
                    capabilities: every_capability(),
                    availability: BackendAvailability::Unavailable {
                        reason: "not installed".into(),
                    },
                    detected_path: None,
                    live_updates: false,
                    in_game_overlay: None,
                    managed_build: false,
                },
            ]
        );

        let serialized = serde_json::to_value(&descriptors).unwrap();
        assert_eq!(serialized[0]["detectedPath"], "/opt/first/layer.json");
        // Nothing detected and no overlay are explicit nulls, not missing fields.
        let second = serialized[1].as_object().unwrap();
        assert!(second.contains_key("detectedPath") && second["detectedPath"].is_null());
        assert!(second.contains_key("inGameOverlay") && second["inGameOverlay"].is_null());
    }

    /// The whole descriptor of each built-in backend as the interface receives
    /// it, with the included vkBasalt build enabled and Gamescope installed.
    #[test]
    fn the_real_adapters_are_described_to_the_interface_with_every_answer_of_their_detection() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = enable_managed_vkbasalt(dir.path());
        let context = context().application_data(dir.path()).gamescope().build();
        let registry =
            BackendRegistry::new(vec![Box::new(VkBasaltBackend), Box::new(GamescopeBackend)]);

        let serialized = serde_json::to_value(registry.descriptors(&context)).unwrap();

        assert_eq!(
            serialized,
            serde_json::json!([
                {
                    "id": "vkbasalt",
                    "name": "vkBasalt",
                    "role": "primary",
                    "capabilities": {
                        "shaderFormats": ["reshadeFx", "lutCube", "lutPng"],
                        "maxEffects": null,
                        "externalTextures": true,
                        "depthBuffer": false,
                        "runtimeParameters": false,
                        "curatedParameters": true,
                        "effectOrdering": true,
                    },
                    "availability": { "status": "available" },
                    "detectedPath": manifest,
                    "liveUpdates": true,
                    "inGameOverlay": { "toggleKey": "End" },
                    "managedBuild": true,
                },
                {
                    "id": "gamescope",
                    "name": "Gamescope",
                    "role": "primary",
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
                    "detectedPath": GAMESCOPE_PROGRAM,
                    "liveUpdates": false,
                    "inGameOverlay": null,
                    "managedBuild": false,
                },
            ])
        );
    }

    /// The evaluation above with the two built-in adapters: what each declares,
    /// then the rules of its own mechanism, then the paths.
    #[test]
    fn with_the_real_adapters_declared_limits_come_first_then_their_own_rules_then_missing_paths() {
        let evaluate = |backend: Box<dyn PostProcessingBackend>, request: Request| {
            let id = backend.id();
            BackendRegistry::new(vec![backend])
                .evaluate(
                    &request.context,
                    &id,
                    &request.game,
                    &request.preset,
                    &request.shaders,
                )
                .unwrap()
        };

        let shaders = vec![shader("/library/Depth.fx")
            .name("Depth")
            .includes(&["/missing/include"])
            .requirements(depth_requirement())
            .build()];
        let gamescope = evaluate(
            Box::new(GamescopeBackend),
            Request {
                context: context()
                    .existing(["/usr/bin/steam", "/library/Depth.fx"])
                    .build(),
                game: game("/usr/bin/steam")
                    .arguments(["-applaunch", "42"])
                    .api(GraphicsApi::Unknown)
                    .build(),
                preset: preset([shaders[0].id]),
                shaders,
            },
        );
        assert_eq!(
            found(&gamescope),
            [
                // Declared: Gamescope has no access to depth data.
                (Code::DepthBufferUnsupported, Error),
                // Gamescope's own rules: a launcher request, an unknown
                // rendering API, include directories.
                (Code::ExecutionEnvironmentUnsupported, Error),
                (Code::ExecutionEnvironmentUnsupported, Warning),
                (Code::IncludesUnsupported, Error),
                // Paths: the include directory does not exist.
                (Code::IncludePathMissing, Error),
            ]
        );
        assert_eq!(gamescope.level, CompatibilityLevel::Unsupported);

        let shaders = vec![shader("/missing/Depth.fx")
            .name("Depth")
            .includes(&["/one", "/two"])
            .requirements(depth_requirement())
            .build()];
        let vkbasalt = evaluate(
            Box::new(VkBasaltBackend),
            Request {
                context: context().existing(["/games/demo", "/one", "/two"]).build(),
                game: game("/games/demo").api(GraphicsApi::OpenGl).build(),
                preset: preset([shaders[0].id]),
                shaders,
            },
        );
        assert_eq!(
            found(&vkbasalt),
            [
                // Declared: vkBasalt has no access to depth data.
                (Code::DepthBufferUnsupported, Error),
                // vkBasalt's own rules: one include directory per
                // configuration, a Vulkan rendering path.
                (Code::BackendConfigurationUnsupported, Error),
                (Code::ExecutionEnvironmentUnsupported, Error),
                // Paths: the shader's source does not exist.
                (Code::ShaderSourceMissing, Error),
            ]
        );
        assert_eq!(vkbasalt.level, CompatibilityLevel::Unsupported);
    }
}
