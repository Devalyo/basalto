use std::collections::BTreeMap;

use crate::domain::{
    BackendCapabilities, BackendDetection, BackendId, BackendRole, CompatibilityIssue,
    CompatibilityIssueCode, CopyLifetime, FileCopy, Game, GraphicsApi, PostProcessingBackend,
    PreparedExecution, Preset, Shader, ShaderFormat, SystemContext,
};

use super::support::{launches_through_running_launcher, shader_map};

pub struct GamescopeBackend;

impl GamescopeBackend {
    fn shader_directory(context: &SystemContext) -> std::path::PathBuf {
        context
            .home_directory
            .as_ref()
            .map(|home| home.join(".local/share"))
            .unwrap_or_else(|| context.user_data_directory.clone())
            .join("gamescope")
            .join("reshade")
            .join("Shaders")
    }
}

impl PostProcessingBackend for GamescopeBackend {
    fn id(&self) -> BackendId {
        BackendId::new("gamescope").expect("static backend id")
    }

    fn name(&self) -> &'static str {
        "Gamescope"
    }

    /// Primary: a backend the project commits to keep working and evaluates,
    /// as opposed to an experimental one, which is optional.
    fn role(&self) -> BackendRole {
        BackendRole::Primary
    }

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

    fn detection(&self, context: &SystemContext) -> BackendDetection {
        match context.find_executable("gamescope") {
            Some(program) => BackendDetection::available().with_detected_path(program),
            None => BackendDetection::unavailable("gamescope executable was not found on PATH"),
        }
    }

    /// Gamescope's own rules: it wraps the process it starts, so that process
    /// must be the game; it cannot confirm an unknown rendering API; and this
    /// adapter installs the effect file alone, without include directories.
    fn compatibility(
        &self,
        _context: &SystemContext,
        game: &Game,
        preset: &Preset,
        shaders: &[Shader],
    ) -> Vec<CompatibilityIssue> {
        let mut issues = Vec::new();
        if launches_through_running_launcher(game) {
            issues.push(CompatibilityIssue::error(
                CompatibilityIssueCode::ExecutionEnvironmentUnsupported,
                "This command asks an already-running launcher to start the game, so Gamescope would wrap the request, not the game. Point the game at its own executable instead.",
            ));
        }
        if game.graphics_api == GraphicsApi::Unknown {
            issues.push(CompatibilityIssue::warning(
                CompatibilityIssueCode::ExecutionEnvironmentUnsupported,
                "The game's rendering API is unknown; compositor launch must be validated at runtime.",
            ));
        }
        for effect in preset.effects.iter().filter(|effect| effect.enabled) {
            if let Some(shader) = shaders.iter().find(|shader| shader.id == effect.shader_id) {
                if !shader.include_paths.is_empty() {
                    issues.push(CompatibilityIssue::error(
                        CompatibilityIssueCode::IncludesUnsupported,
                        format!(
                            "Shader {} declares include paths that the Gamescope adapter cannot install yet.",
                            shader.name
                        ),
                    ));
                }
            }
        }
        issues
    }

    fn managed_output_roots(&self, context: &SystemContext) -> Vec<std::path::PathBuf> {
        vec![Self::shader_directory(context)]
    }

    fn prepare(
        &self,
        context: &SystemContext,
        game: &Game,
        preset: &Preset,
        shaders: &[Shader],
    ) -> Result<PreparedExecution, String> {
        let enabled_effect_count = preset
            .effects
            .iter()
            .filter(|effect| effect.enabled)
            .count();
        if enabled_effect_count > 1 {
            return Err("Gamescope supports one ReShade effect per execution".into());
        }
        let program = context
            .find_executable("gamescope")
            .ok_or("gamescope executable was not found on PATH")?;
        let shader_map = shader_map(shaders);
        let shader_directory = Self::shader_directory(context);
        let mut arguments = Vec::new();
        let mut file_copies = Vec::new();
        for effect in preset.effects.iter().filter(|effect| effect.enabled) {
            let shader = shader_map
                .get(&effect.shader_id)
                .ok_or_else(|| format!("shader {} is missing", effect.shader_id))?;
            if shader.format != ShaderFormat::ReshadeFx {
                return Err(format!("shader {} is not a ReShade FX effect", shader.name));
            }
            let file_name = format!("basalto_{}.fx", shader.id.0.simple());
            arguments.push("--reshade-effect".into());
            arguments.push(file_name.clone());
            // Gamescope's shader directory is shared with the user, so the copy
            // lives only as long as the launch that needs it.
            file_copies.push(FileCopy {
                source: shader.source_path.clone(),
                destination: shader_directory.join(file_name),
                lifetime: CopyLifetime::UntilExit,
            });
        }
        arguments.push("--".into());
        arguments.push(game.program().to_string_lossy().into_owned());
        arguments.extend(game.arguments().iter().cloned());

        Ok(PreparedExecution {
            backend_id: self.id(),
            program,
            arguments,
            working_directory: game.working_directory().map(Into::into),
            environment: BTreeMap::new(),
            generated_files: vec![],
            file_copies,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::{CompatibilitySeverity, ShaderRequirements},
        test_support::{context, effect, game, preset, shader, GAMESCOPE_PROGRAM},
    };

    fn fixture() -> (Game, Preset, Vec<Shader>) {
        let shader = shader("/library/Demo.fx").build();
        (
            game("/games/demo").arguments(["--safe"]).build(),
            preset([shader.id]),
            vec![shader],
        )
    }

    #[test]
    fn is_available_where_its_program_is_on_the_search_path_and_says_so_where_it_is_not() {
        assert_eq!(
            GamescopeBackend.detection(&context().gamescope().build()),
            BackendDetection::available().with_detected_path(GAMESCOPE_PROGRAM)
        );
        // Nothing found, and none of what only another mechanism has: live
        // updates, an in-game overlay, a build included in Basalto.
        assert_eq!(
            GamescopeBackend.detection(&SystemContext::default()),
            BackendDetection::unavailable("gamescope executable was not found on PATH")
        );
    }

    #[test]
    fn prepares_namespaced_effect_and_wrapped_game_command() {
        let (game, preset, shaders) = fixture();
        let context = SystemContext {
            user_data_directory: "/user-data".into(),
            ..context().gamescope().build()
        };

        let prepared = GamescopeBackend
            .prepare(&context, &game, &preset, &shaders)
            .unwrap();
        assert_eq!(
            prepared.program,
            std::path::PathBuf::from(GAMESCOPE_PROGRAM)
        );
        assert_eq!(prepared.arguments[0], "--reshade-effect");
        assert!(prepared.arguments[1].starts_with("basalto_"));
        assert!(prepared.arguments[1].ends_with(".fx"));
        assert_eq!(&prepared.arguments[2..], ["--", "/games/demo", "--safe"]);
        assert!(prepared.file_copies[0]
            .destination
            .to_string_lossy()
            .contains("gamescope/reshade/Shaders/basalto_"));
        assert_eq!(prepared.file_copies[0].lifetime, CopyLifetime::UntilExit);
    }

    #[test]
    fn prepare_reports_a_missing_gamescope_instead_of_planning_its_bare_name() {
        let (game, preset, shaders) = fixture();

        let error = GamescopeBackend
            .prepare(&SystemContext::default(), &game, &preset, &shaders)
            .unwrap_err();

        assert!(
            error.contains("gamescope executable was not found"),
            "{error}"
        );
    }

    #[test]
    fn reports_the_rules_of_its_own_mechanism_and_no_declared_capability() {
        let context = SystemContext::default();
        // Two effects, one needing depth data: both exceed what Gamescope
        // declares. The application reports that for every backend, so the
        // adapter itself has nothing to say about this native Vulkan game.
        let (native, mut preset, mut shaders) = fixture();
        shaders[0].requirements = ShaderRequirements {
            depth_buffer: true,
            ..ShaderRequirements::default()
        };
        let second = shader("/library/Second.fx").name("Second").build();
        preset.effects.push(effect(second.id));
        shaders.push(second);
        assert_eq!(
            GamescopeBackend.compatibility(&context, &native, &preset, &shaders),
            vec![]
        );
        // The rendering API is its concern only when unknown: it composites
        // the game's window, so a Direct3D game raises nothing either.
        let direct3d = game("/games/demo").api(GraphicsApi::Direct3d).build();
        assert_eq!(
            GamescopeBackend.compatibility(&context, &direct3d, &preset, &shaders),
            vec![]
        );

        // Its own rules, in the order it reports them.
        let launcher_request = game("/usr/bin/steam")
            .arguments(["-applaunch", "42"])
            .api(GraphicsApi::Unknown)
            .build();
        shaders[1].include_paths = vec!["/library/include".into()];
        let issues = GamescopeBackend.compatibility(&context, &launcher_request, &preset, &shaders);
        let found: Vec<_> = issues
            .iter()
            .map(|issue| (issue.code, issue.severity))
            .collect();
        assert_eq!(
            found,
            [
                (
                    CompatibilityIssueCode::ExecutionEnvironmentUnsupported,
                    CompatibilitySeverity::Error
                ),
                (
                    CompatibilityIssueCode::ExecutionEnvironmentUnsupported,
                    CompatibilitySeverity::Warning
                ),
                (
                    CompatibilityIssueCode::IncludesUnsupported,
                    CompatibilitySeverity::Error
                ),
            ]
        );
        assert!(issues[0].message.contains("already-running launcher"));
        assert!(issues[1].message.contains("rendering API is unknown"));
        assert!(issues[2]
            .message
            .contains("Shader Second declares include paths"));
    }

    #[test]
    fn prepare_refuses_more_than_one_enabled_effect() {
        let (game, mut preset, mut shaders) = fixture();
        let second = shader("/library/Second.fx").name("Second").build();
        preset.effects.push(effect(second.id));
        shaders.push(second);
        let context = context().gamescope().build();

        // The application refuses this preset first, from the declared maximum
        // of one effect; the plan itself is still never built for two.
        assert_eq!(GamescopeBackend.capabilities().max_effects, Some(1));
        assert!(GamescopeBackend
            .prepare(&context, &game, &preset, &shaders)
            .unwrap_err()
            .contains("one ReShade effect"));
    }

    #[test]
    fn uses_the_directory_gamescope_resolves_from_home() {
        let (game, preset, shaders) = fixture();
        let context = SystemContext {
            user_data_directory: "/custom/xdg-data".into(),
            home_directory: Some("/home/demo".into()),
            ..context().gamescope().build()
        };

        let prepared = GamescopeBackend
            .prepare(&context, &game, &preset, &shaders)
            .unwrap();
        assert!(prepared.file_copies[0]
            .destination
            .starts_with("/home/demo/.local/share/gamescope/reshade/Shaders"));
    }
}
