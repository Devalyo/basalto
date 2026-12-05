//! Whether a preset can be applied to a game through a backend.
//!
//! One evaluation serves every backend, in a fixed order:
//!
//! 1. the preset against the capabilities the backend declares;
//! 2. the issues of the backend's own mechanism;
//! 3. the files and directories the launch needs.
//!
//! Steps 1 and 3 are the same for all backends and happen here. An adapter
//! writes only step 2, so a limit it declares is enforced even when its own
//! code never looks at it.

use crate::{
    domain::{
        BackendCapabilities, BackendId, CompatibilityIssue, CompatibilityIssueCode,
        CompatibilityResult, Game, PostProcessingBackend, Preset, PresetEffect, Shader,
        ShaderRenderingEvidence, StarterEffect, SystemContext,
    },
    infrastructure::verified_starter_effect,
};

/// The compatibility of `preset` with `game` through `backend`. Read-only.
pub(super) fn evaluate(
    backend: &dyn PostProcessingBackend,
    context: &SystemContext,
    game: &Game,
    preset: &Preset,
    shaders: &[Shader],
) -> CompatibilityResult {
    let mut issues = capability_issues(&backend.capabilities(), preset, shaders);
    issues.extend(backend.compatibility(context, game, preset, shaders));
    issues.extend(missing_path_issues(context, game, preset, shaders));
    let mut result = CompatibilityResult::from_issues(issues);
    result.rendering_evidence = rendering_evidence(&backend.id(), preset, shaders);
    result
}

/// The enabled effects of `preset` in order, each with its shader when the
/// catalog has it.
fn enabled_effects<'a>(
    preset: &'a Preset,
    shaders: &'a [Shader],
) -> impl Iterator<Item = (&'a PresetEffect, Option<&'a Shader>)> {
    preset
        .effects
        .iter()
        .filter(|effect| effect.enabled)
        .map(|effect| {
            let shader = shaders.iter().find(|shader| shader.id == effect.shader_id);
            (effect, shader)
        })
}

/// Step 1: what `preset` needs that `capabilities` does not declare.
fn capability_issues(
    capabilities: &BackendCapabilities,
    preset: &Preset,
    shaders: &[Shader],
) -> Vec<CompatibilityIssue> {
    let enabled: Vec<_> = enabled_effects(preset, shaders).collect();
    let mut issues = Vec::new();

    // The preset as a whole: how many effects it enables, and their order.
    if enabled.is_empty() {
        issues.push(CompatibilityIssue::error(
            CompatibilityIssueCode::NoEnabledEffects,
            "The preset has no enabled effects.",
        ));
    }
    match capabilities.max_effects {
        Some(maximum) if enabled.len() > maximum => issues.push(CompatibilityIssue::error(
            CompatibilityIssueCode::EffectCountUnsupported,
            format!(
                "This backend supports at most {maximum} enabled effect(s), but the preset enables {}.",
                enabled.len()
            ),
        )),
        _ if enabled.len() > 1 && !capabilities.effect_ordering => {
            issues.push(CompatibilityIssue::warning(
                CompatibilityIssueCode::EffectOrderingUnsupported,
                "This backend cannot guarantee the requested effect order.",
            ));
        }
        _ => {}
    }

    // Each enabled effect: what its shader needs.
    for (effect, shader) in enabled {
        match shader {
            Some(shader) => issues.extend(effect_issues(capabilities, effect, shader)),
            None => issues.push(CompatibilityIssue::error(
                CompatibilityIssueCode::ShaderMissing,
                format!("Shader {} is missing from the catalog.", effect.shader_id),
            )),
        }
    }
    issues
}

/// What one enabled effect needs that `capabilities` does not declare.
fn effect_issues(
    capabilities: &BackendCapabilities,
    effect: &PresetEffect,
    shader: &Shader,
) -> Vec<CompatibilityIssue> {
    let mut issues = Vec::new();
    if !capabilities.shader_formats.contains(&shader.format) {
        issues.push(CompatibilityIssue::error(
            CompatibilityIssueCode::ShaderFormatUnsupported,
            format!("Shader format {:?} is not supported.", shader.format),
        ));
    }
    if (shader.requirements.external_textures || !shader.texture_paths.is_empty())
        && !capabilities.external_textures
    {
        issues.push(CompatibilityIssue::error(
            CompatibilityIssueCode::ExternalTexturesUnsupported,
            "The shader declares external textures that this backend cannot provide.",
        ));
    }
    if shader.requirements.depth_buffer && !capabilities.depth_buffer {
        issues.push(CompatibilityIssue::error(
            CompatibilityIssueCode::DepthBufferUnsupported,
            "The shader requires game depth data that this backend cannot access.",
        ));
    }
    if !capabilities.runtime_parameters {
        if shader.requirements.runtime_parameters {
            issues.push(CompatibilityIssue::error(
                CompatibilityIssueCode::RuntimeParametersUnsupported,
                "The shader requires configurable runtime parameters that this backend cannot provide.",
            ));
        } else if !effect.parameters.is_empty() && !capabilities.curated_parameters {
            issues.push(CompatibilityIssue::error(
                CompatibilityIssueCode::RuntimeParametersUnsupported,
                "This backend cannot apply these parameter overrides. Remove them to use shader defaults, or select a backend with curated parameter support.",
            ));
        }
    }
    // An included effect is trusted only while its file is the included one;
    // its reviewed controls are what a backend with curated parameters accepts.
    match verified_starter_effect(shader) {
        Err(message) => issues.push(CompatibilityIssue::error(
            CompatibilityIssueCode::ShaderContentModified,
            message,
        )),
        Ok(reviewed) if capabilities.curated_parameters => {
            if let Err(message) = StarterEffect::checked_overrides(reviewed, shader, effect) {
                issues.push(CompatibilityIssue::error(
                    CompatibilityIssueCode::ShaderParametersInvalid,
                    message,
                ));
            }
        }
        Ok(_) => {}
    }
    issues
}

/// Step 3: the game's program and working directory, and each enabled
/// shader's source and dependency directories, when they do not exist.
fn missing_path_issues(
    context: &SystemContext,
    game: &Game,
    preset: &Preset,
    shaders: &[Shader],
) -> Vec<CompatibilityIssue> {
    let mut issues = Vec::new();
    let program = game.program();
    if !context.command_exists(program) {
        issues.push(CompatibilityIssue::error(
            CompatibilityIssueCode::LaunchProgramMissing,
            format!(
                "Game launch program could not be found: {}",
                program.display()
            ),
        ));
    }
    if let Some(directory) = game.working_directory() {
        if !context.directory_exists(directory) {
            issues.push(CompatibilityIssue::error(
                CompatibilityIssueCode::WorkingDirectoryMissing,
                format!(
                    "Game working directory could not be found: {}",
                    directory.display()
                ),
            ));
        }
    }
    for (_, shader) in enabled_effects(preset, shaders) {
        // A shader missing from the catalog was reported in step 1.
        let Some(shader) = shader else {
            continue;
        };
        if !context.file_exists(&shader.source_path) {
            issues.push(CompatibilityIssue::error(
                CompatibilityIssueCode::ShaderSourceMissing,
                format!(
                    "Shader {} source is missing: {}",
                    shader.name,
                    shader.source_path.display()
                ),
            ));
        }
        for include_path in &shader.include_paths {
            if !context.directory_exists(include_path) {
                issues.push(CompatibilityIssue::error(
                    CompatibilityIssueCode::IncludePathMissing,
                    format!(
                        "Shader {} include directory is missing: {}",
                        shader.name,
                        include_path.display()
                    ),
                ));
            }
        }
        for texture_path in &shader.texture_paths {
            if !context.directory_exists(texture_path) {
                issues.push(CompatibilityIssue::error(
                    CompatibilityIssueCode::TexturePathMissing,
                    format!(
                        "Shader {} texture directory is missing: {}",
                        shader.name,
                        texture_path.display()
                    ),
                ));
            }
        }
    }
    issues
}

/// For each enabled effect, the recorded reference runs of that included
/// effect through this backend. Informational: it never changes the level.
fn rendering_evidence(
    backend_id: &BackendId,
    preset: &Preset,
    shaders: &[Shader],
) -> Vec<ShaderRenderingEvidence> {
    enabled_effects(preset, shaders)
        .map(|(effect, shader)| {
            let reviewed = shader.and_then(|shader| verified_starter_effect(shader).ok().flatten());
            ShaderRenderingEvidence {
                shader_id: effect.shader_id,
                source_sha256: reviewed.map(|item| item.sha256.clone()),
                references: reviewed
                    .map(|item| {
                        item.validation
                            .iter()
                            .filter(|reference| reference.backend_id == *backend_id)
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::{
        backends::GamescopeBackend,
        domain::{
            CompatibilityLevel, CompatibilitySeverity, ParameterValue, ShaderFormat, ShaderId,
            ShaderRequirements,
        },
        infrastructure::starter_pack,
        test_support::{
            context, every_capability, game, included_shaders, preset, shader, starter_shader,
            FakeBackend,
        },
    };

    /// A one-effect preset of `shader` that overrides `key`.
    fn with_override(shader: &Shader, key: &str, value: f64) -> Preset {
        let mut preset = preset([shader.id]);
        preset.effects[0].parameters =
            BTreeMap::from([(key.into(), ParameterValue::Number(value))]);
        preset
    }

    /// One row per rule of the declared-capability check: what the backend
    /// declares, the preset and shaders, and the single issue expected.
    #[test]
    fn the_capability_check_reports_every_declared_limit_a_preset_exceeds() {
        use CompatibilityIssueCode as Code;
        use CompatibilitySeverity::{Error, Warning};

        let root = tempfile::tempdir().unwrap();
        let included = starter_shader(&included_shaders(root.path()), "BasaltoExposure.fx");
        // The same registration, pointing at a file with other bytes.
        let mut changed = included.clone();
        changed.source_path = root.path().join("changed").join("BasaltoExposure.fx");
        std::fs::create_dir_all(changed.source_path.parent().unwrap()).unwrap();
        std::fs::write(&changed.source_path, "altered bytes").unwrap();

        let plain = shader("/effects/First.fx").build();
        let second = shader("/effects/Second.fx").name("Second").build();
        let requiring = |requirements: ShaderRequirements| {
            shader("/effects/Demanding.fx")
                .requirements(requirements)
                .build()
        };
        let depth = requiring(ShaderRequirements {
            depth_buffer: true,
            ..ShaderRequirements::default()
        });
        let textures = requiring(ShaderRequirements {
            external_textures: true,
            ..ShaderRequirements::default()
        });
        let texture_directory = shader("/effects/Textured.fx")
            .textures(&["/textures"])
            .build();
        let runtime = requiring(ShaderRequirements {
            runtime_parameters: true,
            ..ShaderRequirements::default()
        });
        let mut lut = shader("/luts/Film.cube").build();
        lut.format = ShaderFormat::LutCube;
        let mut all_disabled = preset([plain.id]);
        all_disabled.effects[0].enabled = false;

        struct Case {
            name: &'static str,
            declared: BackendCapabilities,
            preset: Preset,
            shaders: Vec<Shader>,
            expected: Option<(Code, CompatibilitySeverity, &'static str)>,
        }
        let case =
            |name, declared: BackendCapabilities, preset: Preset, shaders: &[&Shader], expected| {
                Case {
                    name,
                    declared,
                    preset,
                    shaders: shaders.iter().map(|shader| (*shader).clone()).collect(),
                    expected,
                }
            };
        let cases = [
            case(
                "nothing declared is exceeded",
                every_capability(),
                with_override(&included, "BasaltoExposureStops", 0.75),
                &[&included, &plain],
                None,
            ),
            case(
                "no enabled effect",
                every_capability(),
                all_disabled,
                &[&plain],
                Some((Code::NoEnabledEffects, Error, "no enabled effects")),
            ),
            case(
                "more effects than the declared maximum",
                BackendCapabilities {
                    max_effects: Some(1),
                    // Not reported as well: the count already blocks.
                    effect_ordering: false,
                    ..every_capability()
                },
                preset([plain.id, second.id]),
                &[&plain, &second],
                Some((
                    Code::EffectCountUnsupported,
                    Error,
                    "at most 1 enabled effect(s), but the preset enables 2",
                )),
            ),
            case(
                "several effects without a guaranteed order",
                BackendCapabilities {
                    effect_ordering: false,
                    ..every_capability()
                },
                preset([plain.id, second.id]),
                &[&plain, &second],
                Some((
                    Code::EffectOrderingUnsupported,
                    Warning,
                    "cannot guarantee the requested effect order",
                )),
            ),
            case(
                "an effect whose shader left the catalog",
                every_capability(),
                preset([ShaderId::new()]),
                &[&plain],
                Some((Code::ShaderMissing, Error, "is missing from the catalog")),
            ),
            case(
                "a format that is not declared",
                every_capability(),
                preset([lut.id]),
                &[&lut],
                Some((
                    Code::ShaderFormatUnsupported,
                    Error,
                    "Shader format LutCube is not supported",
                )),
            ),
            case(
                "a declared texture requirement",
                BackendCapabilities {
                    external_textures: false,
                    ..every_capability()
                },
                preset([textures.id]),
                &[&textures],
                Some((
                    Code::ExternalTexturesUnsupported,
                    Error,
                    "external textures",
                )),
            ),
            case(
                "texture directories without the requirement flag",
                BackendCapabilities {
                    external_textures: false,
                    ..every_capability()
                },
                preset([texture_directory.id]),
                &[&texture_directory],
                Some((
                    Code::ExternalTexturesUnsupported,
                    Error,
                    "external textures",
                )),
            ),
            case(
                "a depth buffer requirement",
                BackendCapabilities {
                    depth_buffer: false,
                    ..every_capability()
                },
                preset([depth.id]),
                &[&depth],
                Some((Code::DepthBufferUnsupported, Error, "game depth data")),
            ),
            case(
                "a shader that requires runtime parameters",
                BackendCapabilities {
                    runtime_parameters: false,
                    ..every_capability()
                },
                preset([runtime.id]),
                &[&runtime],
                Some((
                    Code::RuntimeParametersUnsupported,
                    Error,
                    "requires configurable runtime parameters",
                )),
            ),
            case(
                "overrides without runtime or curated parameters",
                BackendCapabilities {
                    runtime_parameters: false,
                    curated_parameters: false,
                    ..every_capability()
                },
                with_override(&plain, "strength", 0.5),
                &[&plain],
                Some((
                    Code::RuntimeParametersUnsupported,
                    Error,
                    "Remove them to use shader defaults",
                )),
            ),
            case(
                "an included effect whose file was changed",
                every_capability(),
                preset([changed.id]),
                &[&changed],
                Some((Code::ShaderContentModified, Error, "was modified")),
            ),
            case(
                "an override outside the reviewed range",
                every_capability(),
                with_override(&included, "BasaltoExposureStops", 9.0),
                &[&included],
                Some((
                    Code::ShaderParametersInvalid,
                    Error,
                    "Exposure (stops) must be between -2 and 2",
                )),
            ),
            case(
                "an override of an effect without reviewed controls",
                every_capability(),
                with_override(&plain, "strength", 0.5),
                &[&plain],
                Some((
                    Code::ShaderParametersInvalid,
                    Error,
                    "has no reviewed parameter definitions",
                )),
            ),
        ];

        let mut covered = Vec::new();
        for case in cases {
            let issues = capability_issues(&case.declared, &case.preset, &case.shaders);
            let found: Vec<_> = issues
                .iter()
                .map(|issue| (issue.code, issue.severity))
                .collect();
            let expected: Vec<_> = case
                .expected
                .iter()
                .map(|(code, severity, _)| (*code, *severity))
                .collect();
            assert_eq!(found, expected, "{}: {issues:?}", case.name);
            if let Some((code, _, text)) = case.expected {
                assert!(
                    issues[0].message.contains(text),
                    "{}: {}",
                    case.name,
                    issues[0].message
                );
                covered.push(code);
            }
        }
        // Every code this check can produce has a row above.
        for code in [
            Code::NoEnabledEffects,
            Code::EffectCountUnsupported,
            Code::EffectOrderingUnsupported,
            Code::ShaderMissing,
            Code::ShaderFormatUnsupported,
            Code::ExternalTexturesUnsupported,
            Code::DepthBufferUnsupported,
            Code::RuntimeParametersUnsupported,
            Code::ShaderContentModified,
            Code::ShaderParametersInvalid,
        ] {
            assert!(covered.contains(&code), "no row expects {code:?}");
        }
    }

    /// The evidence of an included effect is the manifest's record of earlier
    /// reference runs. It is shown for the backend those runs used, and only
    /// while the effect's file is the included one.
    #[test]
    fn rendering_evidence_requires_exact_source_and_is_backend_specific() {
        let root = tempfile::tempdir().unwrap();
        let shaders = included_shaders(root.path());
        let shader = starter_shader(&shaders, "BasaltoExposure.fx");
        let preset = preset([shader.id]);
        let game = game("/bin/true").build();
        let context = context().application_data(root.path()).build();
        // A backend with the id the manifest recorded runs for, and another.
        let recorded = &starter_pack().effect(shader.id).unwrap().validation;
        let referenced = FakeBackend::new(recorded[0].backend_id.as_str());
        let other = FakeBackend::new("never-referenced");

        let result = evaluate(&referenced, &context, &game, &preset, &shaders);
        let evidence = &result.rendering_evidence[0];
        assert_eq!(evidence.shader_id, shader.id);
        assert!(evidence.source_sha256.is_some());
        assert!(!evidence.references.is_empty());
        assert!(evidence
            .references
            .iter()
            .all(|reference| reference.backend_id == referenced.id()));
        let result = evaluate(&other, &context, &game, &preset, &shaders);
        assert!(result.rendering_evidence[0].source_sha256.is_some());
        assert_eq!(result.rendering_evidence[0].references, []);

        std::fs::write(&shader.source_path, "altered bytes").unwrap();
        let changed = evaluate(&referenced, &context, &game, &preset, &shaders);
        assert_eq!(changed.level, CompatibilityLevel::Unsupported);
        assert!(changed.rendering_evidence[0].source_sha256.is_none());
        assert_eq!(changed.rendering_evidence[0].references, []);
    }

    /// The included effects against the real Gamescope adapter: what it
    /// declares and its own rules together refuse none of them.
    #[test]
    fn every_included_effect_alone_at_its_defaults_fits_the_real_gamescope_adapter() {
        let root = tempfile::tempdir().unwrap();
        let shaders = included_shaders(root.path());
        let game = game("/bin/true").build();
        let context = context().application_data(root.path()).build();

        for included in &shaders {
            let single = preset([included.id]);
            let result = evaluate(&GamescopeBackend, &context, &game, &single, &shaders);
            assert_ne!(
                result.level,
                CompatibilityLevel::Unsupported,
                "{}: {:?}",
                included.name,
                result.issues
            );
        }
    }
}
