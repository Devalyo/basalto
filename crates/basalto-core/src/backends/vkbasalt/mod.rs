//! The vkBasalt adapter. vkBasalt is a Vulkan layer: the loader places it
//! inside the game's process, where it applies the effects named by one
//! configuration file. A launch through this adapter is therefore the game's
//! own command plus an environment that enables the layer and names that file.
//!
//! This file is the adapter: its answers to the backend contract and the plan
//! of a launch. The parts it is made of:
//!
//! - `detection`: where a usable vkBasalt is (Basalto's managed build or a
//!   system install) and the environment that selects the managed build;
//! - `target`: the rules a game and a preset's files must meet;
//! - `config`: the configuration file written for a game;
//! - `overlay`: what the managed build's in-game overlay is told, and what is
//!   read back from it.
mod config;
mod detection;
mod overlay;
mod target;

use std::{collections::BTreeMap, path::PathBuf};

use crate::{
    domain::{
        BackendCapabilities, BackendDetection, BackendId, BackendRole, CompatibilityIssue,
        CompatibilityIssueCode, Game, GeneratedFile, InGameMenu, PostProcessingBackend,
        PreparedExecution, Preset, Shader, ShaderFormat, SystemContext,
    },
    infrastructure::{active_managed_vkbasalt, LinuxDependencyProbe, RuntimeDependencyProbe},
};

pub struct VkBasaltBackend;

impl PostProcessingBackend for VkBasaltBackend {
    fn id(&self) -> BackendId {
        BackendId::new("vkbasalt").expect("static backend id")
    }

    fn name(&self) -> &'static str {
        "vkBasalt"
    }

    fn role(&self) -> BackendRole {
        BackendRole::Primary
    }

    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            shader_formats: vec![
                ShaderFormat::ReshadeFx,
                ShaderFormat::LutCube,
                ShaderFormat::LutPng,
            ],
            max_effects: None,
            external_textures: true,
            depth_buffer: false,
            runtime_parameters: false,
            curated_parameters: true,
            effect_ordering: true,
        }
    }

    fn detection(&self, context: &SystemContext) -> BackendDetection {
        detection::detect(context)
    }

    fn prepare(
        &self,
        context: &SystemContext,
        game: &Game,
        preset: &Preset,
        shaders: &[Shader],
    ) -> Result<PreparedExecution, String> {
        let config_path = config::config_path(context, game);
        let mut environment = BTreeMap::from([
            ("ENABLE_VKBASALT".into(), "1".into()),
            (
                "VKBASALT_CONFIG_FILE".into(),
                config_path.to_string_lossy().into_owned(),
            ),
        ]);
        if let Some(directory) = active_managed_vkbasalt(context)? {
            // A script warning was already shown and accepted through compatibility.
            target::check_managed_target(context, game)?;
            LinuxDependencyProbe.check(
                &directory
                    .parent()
                    .expect("managed layer directory")
                    .join("libvkbasalt.so"),
            )?;
            let (key, value) = detection::managed_layer_environment(context, directory)?;
            environment.insert(key, value);
        }
        Ok(PreparedExecution {
            backend_id: self.id(),
            program: game.program().into(),
            arguments: game.arguments().to_vec(),
            working_directory: game.working_directory().map(Into::into),
            environment,
            generated_files: vec![GeneratedFile {
                path: config_path,
                contents: config::generate_config(preset, shaders)?.render(),
            }],
            file_copies: vec![],
        })
    }

    /// vkBasalt's own rules: what its configuration file can express, a Vulkan
    /// rendering path, and, when Basalto's bundled build is the selected
    /// runtime, a game that build can attach to.
    fn compatibility(
        &self,
        context: &SystemContext,
        game: &Game,
        preset: &Preset,
        shaders: &[Shader],
    ) -> Vec<CompatibilityIssue> {
        let mut issues = target::target_issues(game, preset, shaders);
        match active_managed_vkbasalt(context) {
            Ok(Some(_)) => match target::check_managed_target(context, game) {
                Ok(None) => {}
                Ok(Some(warning)) => issues.push(CompatibilityIssue::warning(
                    CompatibilityIssueCode::ExecutionEnvironmentUnsupported,
                    warning,
                )),
                Err(error) => issues.push(CompatibilityIssue::error(
                    CompatibilityIssueCode::ExecutionEnvironmentUnsupported,
                    error,
                )),
            },
            Err(message) => issues.push(CompatibilityIssue::error(
                CompatibilityIssueCode::BackendConfigurationUnsupported,
                message,
            )),
            Ok(None) => {}
        }
        issues
    }

    fn managed_output_roots(&self, context: &SystemContext) -> Vec<PathBuf> {
        vec![context
            .application_data_directory
            .join("generated")
            .join("vkbasalt")]
    }

    fn offer_in_game(
        &self,
        context: &SystemContext,
        game: &Game,
        applied: &Preset,
        execution: &mut PreparedExecution,
        menu: &InGameMenu<'_>,
        shaders: &[Shader],
    ) -> Result<(), String> {
        // Without the overlay nothing reads these choices.
        if detection::detect(context).in_game_overlay.is_none() {
            return Ok(());
        }
        overlay::add_in_game_menu(context, game, applied, execution, menu, shaders)
    }

    fn in_game_changes(
        &self,
        context: &SystemContext,
        game: &Game,
        current: Option<&Preset>,
        presets: &[Preset],
        shaders: &[Shader],
    ) -> Result<Option<Preset>, String> {
        overlay::in_game_changes(context, game, current, presets, shaders)
    }

    fn clear_in_game_changes(&self, context: &SystemContext, game: &Game) -> Result<(), String> {
        overlay::clear_in_game_changes(context, game)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::{BackendAvailability, CompatibilitySeverity, ParameterValue, ShaderRequirements},
        test_support::{context, effect, game, included_shaders, preset, shader, starter_shader},
    };

    /// A one-effect preset of a shader whose path has a space, a `#` and a `=`:
    /// characters the configuration format gives a meaning elsewhere.
    pub(super) fn config_fixture() -> (Preset, Vec<Shader>) {
        let shader = shader("/library/space # equals=/Monochrome.fx")
            .name("Monochrome")
            .build();
        (preset([shader.id]), vec![shader])
    }

    #[test]
    fn the_managed_build_adds_live_updates_and_the_overlay_whose_key_the_configuration_sets() {
        let dir = tempfile::tempdir().unwrap();
        let context = SystemContext {
            implicit_layer_override_directories: Some(vec![]),
            ..context().application_data(dir.path()).build()
        };
        // Nothing selected and no system install: no vkBasalt to use, although
        // Basalto includes a build that can be enabled.
        let before = VkBasaltBackend.detection(&context);
        assert!(!before.availability.is_available());
        assert!(before.managed_build);

        let manifest = crate::test_support::enable_managed_vkbasalt(dir.path());

        let detection = VkBasaltBackend.detection(&context);
        assert_eq!(detection.availability, BackendAvailability::Available);
        assert_eq!(detection.detected_path, Some(manifest));
        assert!(detection.live_updates);
        assert!(detection.managed_build);
        let overlay = detection
            .in_game_overlay
            .expect("the managed build's overlay");
        // The key the interface shows is the key the layer is told to use.
        let (preset, shaders) = config_fixture();
        let config = config::generate_config(&preset, &shaders).unwrap().render();
        assert!(
            config
                .lines()
                .any(|line| line == format!("overlayKey = {}", overlay.toggle_key)),
            "{config}"
        );
        assert_eq!(overlay.toggle_key, "End");
    }

    #[test]
    fn unsupported_dependency_layout_is_explained_before_preparation() {
        let (preset, mut shaders) = config_fixture();
        shaders[0].include_paths = vec!["/one".into(), "/two".into()];
        let game = game("vkcube").name("Compatibility check").build();
        let issues =
            VkBasaltBackend.compatibility(&SystemContext::default(), &game, &preset, &shaders);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(
            issues[0].code,
            CompatibilityIssueCode::BackendConfigurationUnsupported
        );
        assert_eq!(issues[0].severity, CompatibilitySeverity::Error);
        assert!(issues[0].message.contains("one shared include directory"));
        assert!(VkBasaltBackend
            .prepare(&SystemContext::default(), &game, &preset, &shaders)
            .is_err());
    }

    #[test]
    fn prepares_isolated_config_and_environment() {
        let game = game("vkcube").arguments(["--validate"]).build();
        let shaders = vec![shader("/effects/Colourfulness.fx")
            .name("Colourfulness")
            .includes(&["/effects"])
            .textures(&["/textures"])
            .build()];
        let preset = preset([shaders[0].id]);
        let context = context().application_data("/app-data").build();

        let prepared = VkBasaltBackend
            .prepare(&context, &game, &preset, &shaders)
            .unwrap();
        assert_eq!(
            prepared.environment.get("ENABLE_VKBASALT"),
            Some(&"1".into())
        );
        assert!(prepared.generated_files[0]
            .contents
            .contains("effects = shader_"));
        assert!(prepared.generated_files[0]
            .contents
            .contains("Colourfulness.fx"));
    }

    #[test]
    fn a_depth_dependent_shader_is_left_to_the_declared_capabilities() {
        let game = game("vkcube").build();
        let shaders = vec![shader("/effects/Depth.fx")
            .name("Depth effect")
            .requirements(ShaderRequirements {
                depth_buffer: true,
                ..ShaderRequirements::default()
            })
            .build()];
        let preset = preset([shaders[0].id]);

        // vkBasalt conservatively declares no depth access. The application
        // refuses the shader from that declaration; the adapter adds nothing.
        assert!(!VkBasaltBackend.capabilities().depth_buffer);
        assert_eq!(
            VkBasaltBackend.compatibility(&SystemContext::default(), &game, &preset, &shaders),
            vec![]
        );
    }

    #[test]
    fn prepare_writes_checked_controls_and_disabled_settings_do_not_leak() {
        let root = tempfile::tempdir().unwrap();
        let shaders = included_shaders(root.path());
        let exposure = starter_shader(&shaders, "BasaltoExposure.fx");
        let mut preset = preset([exposure.id]);
        preset.effects[0]
            .parameters
            .insert("BasaltoExposureStops".into(), ParameterValue::Number(-1.25));
        let game = game("/usr/bin/true").name("Test").build();
        let context = context().application_data(root.path()).build();
        // A reviewed control within its range is no issue of the adapter's own.
        assert_eq!(
            VkBasaltBackend.compatibility(&SystemContext::default(), &game, &preset, &shaders),
            vec![]
        );
        let plan = VkBasaltBackend
            .prepare(&context, &game, &preset, &shaders)
            .unwrap();
        assert!(plan.generated_files[0]
            .contents
            .contains("BasaltoExposureStops = -1.25"));
        preset.effects[0].enabled = false;
        preset.effects[0]
            .parameters
            .insert("bad".into(), ParameterValue::Text("injected".into()));
        preset.effects.push(effect(shaders[0].id));
        let plan = VkBasaltBackend
            .prepare(&context, &game, &preset, &shaders)
            .unwrap();
        let contents = &plan.generated_files[0].contents;
        // The disabled effect is not rendered; for the overlay only its reviewed
        // control keeps a validated number, never arbitrary keys or text.
        let alias = format!("shader_{}", shaders[0].id.0.simple());
        assert!(contents.contains(&format!("effects = {alias}\n")));
        assert!(contents.contains("BasaltoExposureStops = -1.25\n"));
        assert!(!contents.contains("injected") && !contents.contains("bad"));
        preset.effects[1]
            .parameters
            .insert("unknown".into(), ParameterValue::Number(1.0));
        assert!(VkBasaltBackend
            .prepare(&context, &game, &preset, &shaders)
            .unwrap_err()
            .contains("Unknown parameter unknown"));
        // An enabled included effect whose file was changed is not configured,
        // even when the preset overrides none of its controls.
        preset.effects[1].parameters.clear();
        std::fs::write(&shaders[0].source_path, "modified").unwrap();
        assert!(VkBasaltBackend
            .prepare(&context, &game, &preset, &shaders)
            .unwrap_err()
            .contains("was modified"));
    }
}
