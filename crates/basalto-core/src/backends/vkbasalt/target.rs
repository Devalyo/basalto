//! The rules a game and a preset's files must meet for vkBasalt: what its
//! configuration file can express, the game's rendering path, and which
//! programs Basalto's managed build can attach to.
use std::{collections::HashSet, path::Path};

use crate::domain::{
    CompatibilityIssue, CompatibilityIssueCode, ExecutionEnvironment, Game, GraphicsApi, Preset,
    Shader, ShaderFormat, SystemContext,
};

use super::super::support::{launches_through_running_launcher, shader_map};

/// Limits of the configuration file and the game's declared rendering
/// path, independent of which vkBasalt runtime is selected.
pub(super) fn target_issues(
    game: &Game,
    preset: &Preset,
    shaders: &[Shader],
) -> Vec<CompatibilityIssue> {
    let mut issues = Vec::new();
    if let Err(message) = validate_config_paths(preset, shaders) {
        issues.push(CompatibilityIssue::error(
            CompatibilityIssueCode::BackendConfigurationUnsupported,
            message,
        ));
    }
    if launches_through_running_launcher(game) {
        issues.push(CompatibilityIssue::error(
            CompatibilityIssueCode::ExecutionEnvironmentUnsupported,
            "This command asks an already-running launcher to start the game, so the vkBasalt settings would not reach it. Point the game at its own executable instead.",
        ));
    }
    match game.graphics_api {
        GraphicsApi::OpenGl => issues.push(CompatibilityIssue::error(
            CompatibilityIssueCode::ExecutionEnvironmentUnsupported,
            "vkBasalt requires a Vulkan rendering path.",
        )),
        GraphicsApi::Direct3d | GraphicsApi::Unknown => issues.push(CompatibilityIssue::warning(
            CompatibilityIssueCode::ExecutionEnvironmentUnsupported,
            "A Vulkan rendering path could not be confirmed; compatibility must be validated at runtime.",
        )),
        GraphicsApi::Vulkan => {}
    }
    let lut_count = preset
        .effects
        .iter()
        .filter(|effect| effect.enabled)
        .filter_map(|effect| shaders.iter().find(|shader| shader.id == effect.shader_id))
        .filter(|shader| matches!(shader.format, ShaderFormat::LutCube | ShaderFormat::LutPng))
        .count();
    if lut_count > 1 {
        issues.push(CompatibilityIssue::error(
            CompatibilityIssueCode::MultipleLutsUnsupported,
            "vkBasalt can configure only one LUT file for this execution.",
        ));
    }
    issues
}

/// Whether Basalto's managed build, a 64-bit layer, can attach to the game's
/// program. `Ok(Some(warning))` for a launch script, whose final program cannot
/// be inspected; `Err` for targets the layer certainly cannot attach to.
pub(super) fn check_managed_target(
    context: &SystemContext,
    game: &Game,
) -> Result<Option<String>, String> {
    use std::io::Read;
    if !matches!(game.execution_environment, ExecutionEnvironment::Native) {
        return Err("The bundled vkBasalt runs only games whose execution environment is Native (a Linux build started directly). For games run through a compatibility layer such as Wine, use a system vkBasalt install.".into());
    }
    let program = game.program();
    let path = if program.is_absolute() {
        Some(program.to_path_buf())
    } else {
        program
            .to_str()
            .and_then(|name| context.find_executable(name))
    };
    let path = path.ok_or("Cannot resolve the native executable for the bundled backend.")?;
    let mut header = Vec::with_capacity(20);
    std::fs::File::open(&path)
        .and_then(|file| file.take(20).read_to_end(&mut header))
        .map_err(|_| "Cannot inspect the executable architecture for the bundled backend.")?;
    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy();
    if header.starts_with(b"#!") {
        return Ok(Some(format!("{name} is a script, so Basalto cannot check which program it starts. Effects appear only if that program is a 64-bit native Vulkan game; point the game at it directly to remove this warning.")));
    }
    // An ELF file of class 64-bit, little-endian, for the x86-64 machine (62).
    if !header.starts_with(b"\x7fELF")
        || header.len() < 20
        || header[4] != 2
        || header[5] != 1
        || header[18..20] != [62, 0]
    {
        return Err(format!("The bundled backend needs a 64-bit x86 Linux program or a launch script; {name} is neither (for example, a 32-bit binary). Disable managed mode to use a matching system backend."));
    }
    Ok(None)
}

/// What the configuration file can express for the enabled effects of
/// `preset`: representable paths, one technique per effect file, and one
/// include directory and one texture directory shared by all effects.
pub(super) fn validate_config_paths(preset: &Preset, shaders: &[Shader]) -> Result<(), String> {
    let shaders = shader_map(shaders);
    let mut includes = HashSet::new();
    let mut textures = HashSet::new();
    for effect in preset.effects.iter().filter(|effect| effect.enabled) {
        let Some(shader) = shaders.get(&effect.shader_id) else {
            continue;
        };
        if shader.format == ShaderFormat::ReshadeFx
            && technique_names(&shader.source_path).len() > 1
        {
            return Err(format!("{} declares multiple techniques. vkBasalt executes only the first; choose a single-technique variant. This conservative check does not evaluate preprocessor conditions.", shader.name));
        }
        for path in std::iter::once(&shader.source_path)
            .chain(&shader.include_paths)
            .chain(&shader.texture_paths)
        {
            representable(path)?;
        }
        if shader.format == ShaderFormat::ReshadeFx {
            includes.extend(&shader.include_paths);
            textures.extend(&shader.texture_paths);
        }
    }
    if includes.len() > 1 || textures.len() > 1 {
        return Err("vkBasalt supports one shared include directory and one shared texture directory per preset. Use common dependency directories or choose another backend.".into());
    }
    Ok(())
}

/// Whether the configuration can name `path`. The upstream parser strips quotes
/// but has no quote-escape syntax: a path it cannot represent is rejected
/// instead of being written as a different path.
fn representable(path: &Path) -> Result<(), &'static str> {
    let Some(value) = path.to_str() else {
        return Err("vkBasalt configuration requires UTF-8 paths.");
    };
    if !path.is_absolute() || value.contains(['"', '\n', '\r', '\0']) {
        return Err(
            "vkBasalt requires absolute paths without double quotes, nulls or line breaks.",
        );
    }
    Ok(())
}

/// The same rule for an effect that is only listed or offered, not enabled: its
/// source, include and texture paths must all be representable.
pub(super) fn representable_paths(shader: &Shader) -> bool {
    std::iter::once(&shader.source_path)
        .chain(&shader.include_paths)
        .chain(&shader.texture_paths)
        .all(|path| representable(path).is_ok())
}

/// Technique names an FX source declares, skipping comments and string
/// literals. Unreadable or oversized files yield no names.
fn technique_names(path: &Path) -> Vec<String> {
    // This conservative token scan is not a preprocessor or compilation test.
    if !std::fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= 2 * 1024 * 1024)
    {
        return Vec::new();
    }
    let Ok(source) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let tokens = identifier_tokens(&source);
    tokens
        .windows(2)
        .filter(|pair| pair[0] == "technique" || pair[0] == "technique11")
        .map(|pair| pair[1].clone())
        .collect()
}

fn identifier_tokens(source: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let bytes = source.as_bytes();
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] == b'/' && bytes.get(cursor + 1) == Some(&b'/') {
            cursor += 2;
            while cursor < bytes.len() && bytes[cursor] != b'\n' {
                cursor += 1;
            }
            continue;
        }
        if bytes[cursor] == b'/' && bytes.get(cursor + 1) == Some(&b'*') {
            cursor += 2;
            while cursor + 1 < bytes.len() && !(bytes[cursor] == b'*' && bytes[cursor + 1] == b'/')
            {
                cursor += 1;
            }
            cursor = (cursor + 2).min(bytes.len());
            continue;
        }
        if matches!(bytes[cursor], b'"' | b'\'') {
            let quote = bytes[cursor];
            cursor += 1;
            while cursor < bytes.len() {
                if bytes[cursor] == b'\\' {
                    cursor = (cursor + 2).min(bytes.len());
                } else if bytes[cursor] == quote {
                    cursor += 1;
                    break;
                } else {
                    cursor += 1;
                }
            }
            continue;
        }
        if bytes[cursor].is_ascii_alphabetic() || bytes[cursor] == b'_' {
            let start = cursor;
            cursor += 1;
            while cursor < bytes.len()
                && (bytes[cursor].is_ascii_alphanumeric() || bytes[cursor] == b'_')
            {
                cursor += 1;
            }
            tokens.push(source[start..cursor].to_string());
            continue;
        }
        cursor += 1;
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::super::{config::generate_config, tests::config_fixture};
    use super::*;
    use crate::{domain::CompatibilitySeverity, test_support::game};

    #[test]
    fn the_rendering_path_must_be_vulkan_and_one_that_is_not_confirmed_is_a_warning() {
        let (preset, shaders) = config_fixture();
        let issues = |api| target_issues(&game("/games/demo").api(api).build(), &preset, &shaders);

        assert_eq!(issues(GraphicsApi::Vulkan), vec![]);
        assert_eq!(
            issues(GraphicsApi::OpenGl),
            [CompatibilityIssue::error(
                CompatibilityIssueCode::ExecutionEnvironmentUnsupported,
                "vkBasalt requires a Vulkan rendering path.",
            )]
        );
        // Direct3D reaches Vulkan only through a translation layer.
        for unconfirmed in [GraphicsApi::Direct3d, GraphicsApi::Unknown] {
            let issues = issues(unconfirmed);
            assert_eq!(issues.len(), 1, "{unconfirmed:?}: {issues:?}");
            assert_eq!(issues[0].severity, CompatibilitySeverity::Warning);
            assert!(issues[0]
                .message
                .contains("Vulkan rendering path could not be confirmed"));
        }
    }

    #[test]
    fn a_request_to_an_already_running_launcher_is_refused() {
        let (preset, shaders) = config_fixture();
        let request = game("/usr/bin/steam")
            .arguments(["-applaunch", "42"])
            .build();

        let issues = target_issues(&request, &preset, &shaders);

        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(
            (issues[0].code, issues[0].severity),
            (
                CompatibilityIssueCode::ExecutionEnvironmentUnsupported,
                CompatibilitySeverity::Error
            )
        );
        assert!(issues[0].message.contains("already-running launcher"));
    }

    #[test]
    fn managed_build_accepts_x86_64_elf_warns_on_scripts_and_rejects_other_binaries() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("sample");
        let mut header = [0; 20];
        header[..4].copy_from_slice(b"\x7fELF");
        header[4] = 2;
        header[5] = 1;
        header[18] = 62;
        std::fs::write(&program, header).unwrap();
        let game = game(&program).name("Architecture fixture").build();
        let context = SystemContext::default();
        assert_eq!(check_managed_target(&context, &game), Ok(None));
        header[4] = 1;
        std::fs::write(&program, header).unwrap();
        assert!(check_managed_target(&context, &game).is_err());
        std::fs::write(&program, b"#!/bin/sh").unwrap();
        assert!(check_managed_target(&context, &game)
            .unwrap()
            .is_some_and(|warning| warning.contains("sample is a script")));
        std::fs::write(&program, b"MZ").unwrap();
        assert!(check_managed_target(&context, &game).is_err());
    }

    #[test]
    fn multiple_techniques_block_but_multiple_passes_do_not() {
        let root = tempfile::tempdir().unwrap();
        let (mut preset, mut shaders) = config_fixture();
        shaders[0].source_path = root.path().join("test.fx");
        std::fs::write(
            &shaders[0].source_path,
            "technique First { pass {} pass {} }",
        )
        .unwrap();
        assert!(generate_config(&preset, &shaders).is_ok());
        std::fs::write(
            &shaders[0].source_path,
            "// technique Ignored\ntechnique First { pass {} } technique Second { pass {} }",
        )
        .unwrap();
        assert!(generate_config(&preset, &shaders)
            .unwrap_err()
            .contains("multiple techniques"));
        preset.effects[0].enabled = false;
        assert!(validate_config_paths(&preset, &shaders).is_ok());
    }

    #[test]
    fn technique_scanner_ignores_comments() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Demo.fx");
        std::fs::write(
            &path,
            "// technique Fake\n/* technique AlsoFake */\nstatic const string Text = \"technique StringFake\";\ntechnique Real { pass {} }",
        )
        .unwrap();
        assert_eq!(technique_names(&path), ["Real"]);
    }

    #[test]
    fn paths_without_an_upstream_representation_are_rejected() {
        let (preset, mut shaders) = config_fixture();
        for path in [
            "/effects/quote\".fx",
            "/effects/new\nline.fx",
            "relative.fx",
        ] {
            shaders[0].source_path = path.into();
            assert!(generate_config(&preset, &shaders).is_err());
        }
    }
}
