//! The in-game overlay of Basalto's managed build. Written for it, as settings
//! of the configuration: the preset's effects with their controls, the presets
//! the game can switch to and the library effects it can add. Read back from
//! it: the state file it writes when the user changes something in the game.
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
};

use crate::{
    domain::{
        Game, GeneratedFile, InGameMenu, ParameterValue, PreparedExecution, Preset, PresetEffect,
        PresetId, Shader, ShaderFormat, ShaderId, SystemContext,
    },
    infrastructure::{
        fs_guard::{read_regular_bounded, BoundedReadError},
        starter_pack, verified_starter_effect,
    },
};

use super::{
    super::support::shader_map,
    config::{config_path, generate_config, label_value, path_value, reshade_alias, ConfigLines},
    target::representable_paths,
};

/// The key that opens and closes the overlay. The generated configuration sets
/// it and the detection reports it.
pub(super) const TOGGLE_KEY: &str = "End";

/// The largest state file that is read. The overlay writes a few lines per
/// effect; anything larger is not its state.
const STATE_LIMIT: u64 = 64 * 1024;

// What is written for the overlay.

/// What the managed build's overlay shows: every listed effect of the preset in
/// order (disabled ones too, so they can be switched on in-game) with display
/// names and the folders their includes and textures need, and the reviewed
/// controls of included effects with their current values. `config` is the
/// configuration so far: a value it already sets is not repeated.
pub(super) fn overlay_settings(
    preset: &Preset,
    shaders: &HashMap<ShaderId, &Shader>,
    config: &ConfigLines,
) -> Result<ConfigLines, String> {
    let mut lines = ConfigLines::default();
    lines.push("basaltoPreset", label_value(&preset.name));
    let mut listed = Vec::new();
    for (effect, alias) in preset
        .effects
        .iter()
        .zip(overlay_aliases(&preset.effects, shaders))
    {
        let Some(alias) = alias else {
            continue;
        };
        let shader = shaders.get(&effect.shader_id).ok_or("missing shader")?;
        if !effect.enabled {
            match shader.format {
                ShaderFormat::ReshadeFx => lines.push(&alias, path_value(&shader.source_path)),
                _ => lines.push("lutFile", path_value(&shader.source_path)),
            }
        }
        lines.append(effect_description(
            &alias,
            shader,
            &effect.parameters,
            config,
        ));
        listed.push(alias);
    }
    lines.push("basaltoEffects", listed.join(":"));
    Ok(lines)
}

/// The overlay's alias for each effect, or `None` when it is not listed: GLSL
/// effects, every LUT but one (vkBasalt has one LUT slot: the enabled LUT, or
/// else the first) and disabled effects that need more than one include or
/// texture folder (the configuration names one) or whose paths the
/// configuration cannot represent (enabled effects passed that check already).
fn overlay_aliases(
    effects: &[PresetEffect],
    shaders: &HashMap<ShaderId, &Shader>,
) -> Vec<Option<String>> {
    let luts = || {
        effects.iter().enumerate().filter(|(_, effect)| {
            shaders.get(&effect.shader_id).is_some_and(|shader| {
                matches!(shader.format, ShaderFormat::LutCube | ShaderFormat::LutPng)
                    && (effect.enabled || representable_paths(shader))
            })
        })
    };
    let listed_lut = luts()
        .find(|(_, effect)| effect.enabled)
        .or_else(|| luts().next())
        .map(|(index, _)| index);
    effects
        .iter()
        .enumerate()
        .map(|(index, effect)| {
            let shader = shaders.get(&effect.shader_id)?;
            match shader.format {
                ShaderFormat::ReshadeFx => {
                    (effect.enabled || can_be_offered(shader)).then(|| reshade_alias(shader.id))
                }
                ShaderFormat::LutCube | ShaderFormat::LutPng if listed_lut == Some(index) => {
                    Some("lut".into())
                }
                _ => None,
            }
        })
        .collect()
}

/// Whether a ReShade FX effect the configuration does not enable can still be
/// offered in the overlay: a disabled effect of the preset, to switch on, or a
/// library effect, to add. It needs at most one include and one texture folder
/// (the configuration names one of each per effect) and paths the configuration
/// can represent.
fn can_be_offered(shader: &Shader) -> bool {
    shader.include_paths.len() <= 1
        && shader.texture_paths.len() <= 1
        && representable_paths(shader)
}

/// Display name, folders and reviewed controls of one listed or offered effect,
/// with the values `overrides` gives the controls. A value `config` already
/// sets (an enabled effect's setting) is not repeated.
fn effect_description(
    alias: &str,
    shader: &Shader,
    overrides: &BTreeMap<String, ParameterValue>,
    config: &ConfigLines,
) -> ConfigLines {
    let mut lines = ConfigLines::default();
    lines.push(format!("{alias}.label"), label_value(&shader.name));
    if let [folder] = shader.include_paths.as_slice() {
        lines.push(format!("{alias}.includePath"), path_value(folder));
    }
    if let [folder] = shader.texture_paths.as_slice() {
        lines.push(format!("{alias}.texturePath"), path_value(folder));
    }
    // Enabled effects were verified with their settings; a changed disabled
    // file only loses its controls here.
    let Ok(Some(metadata)) = verified_starter_effect(shader) else {
        return lines;
    };
    if metadata.parameters.is_empty() {
        return lines;
    }
    let keys: Vec<_> = metadata.parameters.iter().map(|p| p.key.as_str()).collect();
    lines.push(format!("{alias}.params"), keys.join(":"));
    for parameter in &metadata.parameters {
        let key = &parameter.key;
        if !config.contains(key) {
            // Disabled effects' settings are not validated on save; out of
            // range falls back to the default.
            lines.push(key, parameter.value_or_default(overrides));
        }
        lines.push(format!("{key}.label"), label_value(&parameter.label));
        lines.push(format!("{key}.min"), parameter.min);
        lines.push(format!("{key}.max"), parameter.max);
        lines.push(format!("{key}.step"), parameter.step);
    }
    lines
}

/// The overlay's preset row and "Add effect" row: the presets the game can
/// switch to, each as a ready configuration file, and the effects it can add.
/// The applied preset's file is the main configuration; the others are written
/// beside it, before it, so they exist when the layer reads the new list.
pub(super) fn add_in_game_menu(
    context: &SystemContext,
    game: &Game,
    applied: &Preset,
    execution: &mut PreparedExecution,
    menu: &InGameMenu<'_>,
    shaders: &[Shader],
) -> Result<(), String> {
    let main = config_path(context, game);
    let main_index = execution
        .generated_files
        .iter()
        .position(|file| file.path == main)
        .ok_or("the vkBasalt configuration is missing")?;
    // The plan holds the applied preset's configuration as text. Its settings
    // are generated again, not parsed back from that text. The two differ only
    // if the plan was made for another preset or an effect file changed since.
    let applied_config = generate_config(applied, shaders)?;
    if applied_config.render() != execution.generated_files[main_index].contents {
        return Err(
            "The prepared vkBasalt configuration no longer matches the preset; an effect file may have changed meanwhile. Apply the preset again."
                .into(),
        );
    }
    let directory = main.with_file_name("presets");
    let mut files = Vec::new();
    for preset in &menu.presets {
        if preset.id == applied.id {
            files.push((*preset, main.clone(), applied_config.clone()));
        } else if let Ok(config) = generate_config(preset, shaders) {
            // A preset that cannot be configured right now is simply not offered.
            files.push((
                *preset,
                directory.join(format!("{}.conf", preset.id)),
                config,
            ));
        }
    }
    let listed: Vec<(&Preset, PathBuf)> = files
        .iter()
        .map(|(preset, path, _)| (*preset, path.clone()))
        .collect();
    let applied_listed = listed.iter().any(|(preset, _)| preset.id == applied.id);
    let mut main_config = applied_config;
    let additions = menu_lines(
        &main_config,
        applied_listed.then_some(applied.id),
        &listed,
        &menu.library,
    );
    main_config.append(additions);
    execution.generated_files[main_index].contents = main_config.render();
    let mut others = Vec::new();
    for (preset, path, mut config) in files {
        if path == main {
            continue;
        }
        let additions = menu_lines(&config, Some(preset.id), &listed, &menu.library);
        config.append(additions);
        others.push(GeneratedFile {
            path,
            contents: config.render(),
        });
    }
    execution
        .generated_files
        .splice(main_index..main_index, others);
    Ok(())
}

/// The settings added to one configuration (`config`) for the overlay's menu.
/// Aliases and values the configuration already defines are not repeated.
pub(super) fn menu_lines(
    config: &ConfigLines,
    preset_id: Option<PresetId>,
    presets: &[(&Preset, PathBuf)],
    library: &[&Shader],
) -> ConfigLines {
    let mut lines = ConfigLines::default();
    if let Some(id) = preset_id {
        lines.push("basaltoPresetId", id);
    }
    let preset_alias = |preset: &Preset| format!("preset_{}", preset.id.0.simple());
    lines.push(
        "basaltoPresets",
        presets
            .iter()
            .map(|(preset, _)| preset_alias(preset))
            .collect::<Vec<_>>()
            .join(":"),
    );
    for (preset, path) in presets {
        let alias = preset_alias(preset);
        lines.push(format!("{alias}.label"), label_value(&preset.name));
        lines.push(format!("{alias}.id"), preset.id);
        lines.push(format!("{alias}.file"), path_value(path));
    }
    let offered: Vec<_> = library
        .iter()
        .filter(|shader| shader.format == ShaderFormat::ReshadeFx && can_be_offered(shader))
        .collect();
    lines.push(
        "basaltoLibrary",
        offered
            .iter()
            .map(|shader| reshade_alias(shader.id))
            .collect::<Vec<_>>()
            .join(":"),
    );
    // A library effect is offered as it is added: with no overrides.
    let no_overrides = BTreeMap::new();
    for shader in offered {
        let alias = reshade_alias(shader.id);
        if config.contains(&format!("{alias}.label")) {
            continue; // listed in this preset: already described
        }
        if !config.contains(&alias) {
            lines.push(&alias, path_value(&shader.source_path));
        }
        lines.append(effect_description(&alias, shader, &no_overrides, config));
    }
    lines
}

// What is read back from the overlay.

/// Written by the managed build's overlay next to the generated configuration.
fn overlay_state_path(context: &SystemContext, game: &Game) -> PathBuf {
    let mut path = config_path(context, game).into_os_string();
    path.push(".overlay");
    path.into()
}

/// The preset the game uses after the changes made in its overlay, or `None`
/// when the overlay wrote no state or the state equals `current`.
pub(super) fn in_game_changes(
    context: &SystemContext,
    game: &Game,
    current: Option<&Preset>,
    presets: &[Preset],
    shaders: &[Shader],
) -> Result<Option<Preset>, String> {
    let Some(text) = read_state(&overlay_state_path(context, game))? else {
        return Ok(None);
    };
    let values = parse_settings(&text);
    let Some(enabled) = values.get("effects") else {
        return Ok(None);
    };
    let enabled: HashSet<&str> = enabled
        .split(':')
        .filter(|alias| !alias.is_empty())
        .collect();
    // The preset the game showed last: one it switched to in the overlay, or
    // the one Basalto applied. A preset deleted since then cannot be imported.
    let base = match values.get("preset") {
        Some(id) => match presets
            .iter()
            .chain(current)
            .find(|preset| preset.id.to_string() == *id)
        {
            Some(preset) => Some(preset),
            None => return Ok(None),
        },
        None => current,
    };
    let base_effects = base
        .map(|preset| preset.effects.as_slice())
        .unwrap_or_default();
    let by_id = shader_map(shaders);
    let aliases = overlay_aliases(base_effects, &by_id);
    // The overlay's list in order; a state file without it kept the list.
    let order: Vec<&str> = match values.get("basaltoEffects") {
        Some(list) => list.split(':').filter(|alias| !alias.is_empty()).collect(),
        None => aliases.iter().flatten().map(String::as_str).collect(),
    };
    let mut used = vec![false; base_effects.len()];
    let mut effects = Vec::new();
    for alias in order {
        let mut effect = match (0..base_effects.len())
            .find(|&index| !used[index] && aliases[index].as_deref() == Some(alias))
        {
            Some(index) => {
                used[index] = true;
                base_effects[index].clone()
            }
            // Added in the game from the library.
            None => match shaders.iter().find(|shader| {
                shader.format == ShaderFormat::ReshadeFx && reshade_alias(shader.id) == alias
            }) {
                Some(shader) => PresetEffect {
                    shader_id: shader.id,
                    enabled: true,
                    parameters: BTreeMap::new(),
                },
                None => continue,
            },
        };
        effect.enabled = enabled.contains(alias);
        import_values(&mut effect, &values);
        effects.push(effect);
    }
    // Listed effects missing from the overlay's list were removed in the game;
    // effects the overlay never listed keep their place.
    for (index, effect) in base_effects.iter().enumerate() {
        if aliases[index].is_none() {
            effects.insert(index.min(effects.len()), effect.clone());
        }
    }
    let changed = Preset {
        id: base.map_or_else(PresetId::new, |preset| preset.id),
        name: base.map_or_else(
            || format!("{} (in game)", game.name),
            |preset| preset.name.clone(),
        ),
        effects,
    };
    let unchanged = match (base, current) {
        (Some(base), Some(current)) => base.id == current.id && changed == *current,
        (None, None) => changed.effects.is_empty(),
        _ => false,
    };
    Ok((!unchanged).then_some(changed))
}

/// Forgets the changes made in the game by removing the overlay's state file.
pub(super) fn clear_in_game_changes(context: &SystemContext, game: &Game) -> Result<(), String> {
    match std::fs::remove_file(overlay_state_path(context, game)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
        _ => Ok(()),
    }
}

/// The text of the overlay's state file, or `None` when there is none. This is
/// the one file of the adapter that another process writes (the game, through
/// the layer's overlay), so it is read defensively: only a regular file (a
/// symbolic link is refused, not followed) and never more than `STATE_LIMIT`
/// bytes.
fn read_state(path: &Path) -> Result<Option<String>, String> {
    match read_regular_bounded(path, STATE_LIMIT) {
        Ok(Some(bytes)) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Ok(None) => Ok(None),
        Err(BoundedReadError::TooLarge) => Err(format!("{} is too large", path.display())),
        Err(BoundedReadError::NotRegular) => {
            Err(format!("{} is not a regular file", path.display()))
        }
        // Removed between the check and the read: no state, as when it was absent.
        Err(BoundedReadError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(None)
        }
        Err(BoundedReadError::Io(error)) => Err(error.to_string()),
    }
}

/// The `key = value` lines of a state file, by key. Comment lines and lines
/// without `=` are skipped; of a repeated key the last value counts.
fn parse_settings(text: &str) -> BTreeMap<&str, &str> {
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
        .collect()
}

/// Values of an effect's reviewed controls from the overlay's state file:
/// listed keys within range only; the default removes the override. A key the
/// file does not have, or whose value is not a number, leaves the override as
/// it was.
fn import_values(effect: &mut PresetEffect, values: &BTreeMap<&str, &str>) {
    let Some(metadata) = starter_pack().effect(effect.shader_id) else {
        return;
    };
    for parameter in &metadata.parameters {
        if let Some(value) = values
            .get(parameter.key.as_str())
            .and_then(|value| value.parse::<f64>().ok())
        {
            parameter.import(&mut effect.parameters, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{tests::config_fixture, VkBasaltBackend};
    use super::*;
    use crate::{
        domain::PostProcessingBackend,
        test_support::{context, effect, game, included_shaders, preset, shader, starter_shader},
    };

    #[test]
    fn overlay_metadata_lists_every_effect_with_controls_and_current_values() {
        let root = tempfile::tempdir().unwrap();
        let shaders = included_shaders(root.path());
        let exposure = starter_shader(&shaders, "BasaltoExposure.fx");
        let mono = starter_shader(&shaders, "BasaltoMonochrome.fx");
        let mut preset = preset([exposure.id, mono.id]);
        preset.name = "Quake \"look\"".into();
        preset.effects[0]
            .parameters
            .insert("BasaltoExposureStops".into(), ParameterValue::Number(0.75));
        preset.effects[1].enabled = false;
        let config = generate_config(&preset, &shaders).unwrap().render();
        let (e, m) = (
            format!("shader_{}", exposure.id.0.simple()),
            format!("shader_{}", mono.id.0.simple()),
        );
        for line in [
            "overlay = True".to_owned(),
            format!("effects = {e}"),
            format!("basaltoEffects = {e}:{m}"),
            "basaltoPreset = \"Quake look\"".into(),
            format!("{m} = {}", path_value(&mono.source_path)),
            format!("{m}.label = \"Monochrome\""),
            format!("{e}.params = BasaltoExposureStops"),
            "BasaltoExposureStops.label = \"Exposure (stops)\"".into(),
            "BasaltoExposureStops.min = -2".into(),
            "BasaltoExposureStops.step = 0.05".into(),
        ] {
            assert!(
                config.lines().any(|l| l == line),
                "missing {line:?} in\n{config}"
            );
        }
        let values: Vec<_> = config
            .lines()
            .filter(|l| l.starts_with("BasaltoExposureStops ="))
            .collect();
        assert_eq!(values, ["BasaltoExposureStops = 0.75"]);
    }

    #[test]
    fn in_game_changes_import_valid_values_and_toggles_only() {
        let root = tempfile::tempdir().unwrap();
        let shaders = included_shaders(root.path());
        let exposure = starter_shader(&shaders, "BasaltoExposure.fx");
        let vignette = starter_shader(&shaders, "BasaltoVignette.fx");
        let mut preset = preset([exposure.id, vignette.id]);
        preset.effects[0]
            .parameters
            .insert("BasaltoExposureStops".into(), ParameterValue::Number(1.0));
        let game = game("/bin/true").build();
        let context = context().application_data(root.path()).build();
        let presets = [preset.clone()];
        assert_eq!(
            in_game_changes(&context, &game, Some(&preset), &presets, &shaders),
            Ok(None)
        );
        let state = overlay_state_path(&context, &game);
        std::fs::create_dir_all(state.parent().unwrap()).unwrap();
        std::fs::write(
            &state,
            format!(
                "# Written by the Basalto overlay\neffects = shader_{}\nBasaltoExposureStops = 0.25\nBasaltoVignetteStrength = 7\ninjected = 1\n",
                exposure.id.0.simple()
            ),
        )
        .unwrap();
        let changed = in_game_changes(&context, &game, Some(&preset), &presets, &shaders)
            .unwrap()
            .unwrap();
        // 0.25 is the default, so the override goes; 7 is out of range; unknown keys are ignored.
        assert!(changed.effects[0].parameters.is_empty());
        assert!(!changed.effects[1].enabled && changed.effects[1].parameters.is_empty());
        clear_in_game_changes(&context, &game).unwrap();
        assert!(!state.exists());
        clear_in_game_changes(&context, &game).unwrap();
    }

    #[test]
    fn in_game_switches_additions_and_removals_come_back_as_a_preset() {
        let root = tempfile::tempdir().unwrap();
        let shaders = included_shaders(root.path());
        let exposure = starter_shader(&shaders, "BasaltoExposure.fx");
        let vignette = starter_shader(&shaders, "BasaltoVignette.fx");
        let sepia = starter_shader(&shaders, "BasaltoSepia.fx");
        let applied = preset([exposure.id]);
        let mut other = preset([exposure.id, vignette.id]);
        other.id = PresetId::new();
        other.name = "Other".into();
        let presets = [applied.clone(), other.clone()];
        let game = game("/bin/true").build();
        let context = context().application_data(root.path()).build();
        let state = overlay_state_path(&context, &game);
        std::fs::create_dir_all(state.parent().unwrap()).unwrap();
        let (e, v, s) = (
            reshade_alias(exposure.id),
            reshade_alias(vignette.id),
            reshade_alias(sepia.id),
        );
        // Switched to "Other", removed Exposure, added Sepia after Vignette.
        std::fs::write(
            &state,
            format!(
                "preset = {}\nbasaltoEffects = {v}:{s}\neffects = {s}\nBasaltoExposureStops = 1\n",
                other.id
            ),
        )
        .unwrap();
        let changed = in_game_changes(&context, &game, Some(&applied), &presets, &shaders)
            .unwrap()
            .unwrap();
        assert_eq!((changed.id, changed.name.as_str()), (other.id, "Other"));
        let ids: Vec<_> = changed
            .effects
            .iter()
            .map(|e| (e.shader_id, e.enabled))
            .collect();
        assert_eq!(ids, [(vignette.id, false), (sepia.id, true)]);
        // Only switched: still a change, because the game shows another preset.
        std::fs::write(
            &state,
            format!(
                "preset = {}\nbasaltoEffects = {e}:{v}\neffects = {e}:{v}\n",
                other.id
            ),
        )
        .unwrap();
        let switched = in_game_changes(&context, &game, Some(&applied), &presets, &shaders)
            .unwrap()
            .unwrap();
        assert_eq!(switched, other);
        // Effects tried in a game without a preset become a new one.
        std::fs::write(&state, format!("basaltoEffects = {s}\neffects = {s}\n")).unwrap();
        let new = in_game_changes(&context, &game, None, &presets, &shaders)
            .unwrap()
            .unwrap();
        assert!(!presets.iter().any(|preset| preset.id == new.id));
        assert_eq!(new.effects.len(), 1);
        // A preset deleted since cannot be imported; unknown aliases are ignored.
        std::fs::write(
            &state,
            format!(
                "preset = {}\nbasaltoEffects = injected\neffects = injected\n",
                PresetId::new()
            ),
        )
        .unwrap();
        assert_eq!(
            in_game_changes(&context, &game, Some(&applied), &presets, &shaders),
            Ok(None)
        );
    }

    /// A state that says what the applied preset says is no change, although
    /// the file exists.
    #[test]
    fn a_state_that_equals_the_applied_preset_is_no_change() {
        let root = tempfile::tempdir().unwrap();
        let shaders = [shader("/effects/demo.fx").build()];
        let applied = preset([shaders[0].id]);
        let presets = [applied.clone()];
        let game = game("/bin/true").build();
        let context = context().application_data(root.path()).build();
        // Where the layer writes it: beside the game's configuration.
        let state = root.path().join(format!(
            "generated/vkbasalt/{}/vkBasalt.conf.overlay",
            game.id
        ));
        assert_eq!(state, overlay_state_path(&context, &game));
        std::fs::create_dir_all(state.parent().unwrap()).unwrap();
        let read = || in_game_changes(&context, &game, Some(&applied), &presets, &shaders);

        std::fs::write(
            &state,
            format!("effects = shader_{}\n", shaders[0].id.0.simple()),
        )
        .unwrap();
        assert_eq!(read(), Ok(None));

        // The same file with the effect switched off is one.
        std::fs::write(&state, "effects =\n").unwrap();
        assert!(read().unwrap().is_some());
    }

    /// The state file is written by the game's process, so only a regular
    /// file of a bounded size is read; a missing one means no changes.
    #[test]
    fn the_state_file_is_read_only_when_regular_and_at_most_64_kib() {
        let root = tempfile::tempdir().unwrap();
        let shaders = included_shaders(root.path());
        let exposure = starter_shader(&shaders, "BasaltoExposure.fx");
        let preset = preset([exposure.id]);
        let presets = [preset.clone()];
        let game = game("/bin/true").build();
        let context = context().application_data(root.path()).build();
        let read = || in_game_changes(&context, &game, Some(&preset), &presets, &shaders);
        let state = overlay_state_path(&context, &game);
        std::fs::create_dir_all(state.parent().unwrap()).unwrap();
        // Switches the only effect off: a change when it is read.
        let contents = "effects = \n";

        assert_eq!(read(), Ok(None), "no file");
        std::fs::write(&state, contents).unwrap();
        assert!(read()
            .unwrap()
            .is_some_and(|changed| !changed.effects[0].enabled));

        // The same contents behind a link are not read, wherever the link leads.
        let elsewhere = root.path().join("elsewhere.overlay");
        std::fs::rename(&state, &elsewhere).unwrap();
        for target in [elsewhere.clone(), root.path().join("absent")] {
            std::os::unix::fs::symlink(&target, &state).unwrap();
            assert_eq!(
                read(),
                Err(format!("{} is not a regular file", state.display()))
            );
            // Discarding the changes removes the link, not what it points to.
            clear_in_game_changes(&context, &game).unwrap();
            assert!(state.symlink_metadata().is_err());
        }
        assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), contents);

        let mut padded = contents.as_bytes().to_vec();
        padded.resize(64 * 1024, b'#');
        std::fs::write(&state, &padded).unwrap();
        assert!(read().unwrap().is_some(), "exactly the limit");
        padded.push(b'#');
        std::fs::write(&state, &padded).unwrap();
        assert_eq!(read(), Err(format!("{} is too large", state.display())));
    }

    #[test]
    fn in_game_menu_offers_other_presets_as_files_and_a_library() {
        let root = tempfile::tempdir().unwrap();
        let shaders = included_shaders(root.path());
        let exposure = starter_shader(&shaders, "BasaltoExposure.fx");
        let sepia = starter_shader(&shaders, "BasaltoSepia.fx");
        let applied = preset([exposure.id]);
        let mut other = preset([sepia.id]);
        other.id = PresetId::new();
        other.name = "Warm \"tone\"".into();
        let game = game("/bin/true").build();
        let context = context().application_data(root.path()).build();
        let mut execution = VkBasaltBackend
            .prepare(&context, &game, &applied, &shaders)
            .unwrap();
        let menu = InGameMenu {
            presets: vec![&applied, &other],
            library: vec![&exposure, &sepia],
        };
        add_in_game_menu(&context, &game, &applied, &mut execution, &menu, &shaders).unwrap();
        let main = config_path(&context, &game);
        let other_path = main
            .with_file_name("presets")
            .join(format!("{}.conf", other.id));
        let paths: Vec<_> = execution.generated_files.iter().map(|f| &f.path).collect();
        assert_eq!(
            paths,
            [&other_path, &main],
            "other presets are written first"
        );
        let (other_text, main_text) = (
            &execution.generated_files[0].contents,
            &execution.generated_files[1].contents,
        );
        let (a, o) = (
            format!("preset_{}", applied.id.0.simple()),
            format!("preset_{}", other.id.0.simple()),
        );
        let (e, s) = (reshade_alias(exposure.id), reshade_alias(sepia.id));
        for (text, id) in [(main_text, applied.id), (other_text, other.id)] {
            for line in [
                format!("basaltoPresetId = {id}"),
                format!("basaltoPresets = {a}:{o}"),
                format!("{o}.label = \"Warm tone\""),
                format!("{o}.file = {}", path_value(&other_path)),
                format!("{a}.file = {}", path_value(&main)),
                format!("basaltoLibrary = {e}:{s}"),
            ] {
                assert!(
                    text.lines().any(|l| l == line),
                    "missing {line:?} in\n{text}"
                );
            }
            // Every alias and label is defined exactly once per file.
            for key in [format!("{e}.label"), format!("{s}.label"), format!("{s} ")] {
                assert_eq!(
                    text.lines().filter(|l| l.starts_with(&key)).count(),
                    1,
                    "{key} in\n{text}"
                );
            }
        }
        assert!(main_text.contains(&format!("\n{s} = {}\n", path_value(&sepia.source_path))));
        assert!(other_text.contains(&format!("\neffects = {s}\n")));
        assert!(main_text.contains("BasaltoSepiaStrength.label"));
    }

    /// The menu is added to the configuration the plan was made with. A plan
    /// whose text is no longer what the preset generates is refused, not edited.
    #[test]
    fn the_menu_is_refused_for_a_plan_that_no_longer_matches_the_preset() {
        let root = tempfile::tempdir().unwrap();
        let shaders = included_shaders(root.path());
        let exposure = starter_shader(&shaders, "BasaltoExposure.fx");
        let applied = preset([exposure.id]);
        let game = game("/bin/true").build();
        let context = context().application_data(root.path()).build();
        let mut execution = VkBasaltBackend
            .prepare(&context, &game, &applied, &shaders)
            .unwrap();
        let prepared = execution.clone();
        let menu = InGameMenu {
            presets: vec![&applied],
            library: vec![],
        };
        // The same preset with another setting: not what the plan was made for.
        let mut edited = applied.clone();
        edited.effects[0]
            .parameters
            .insert("BasaltoExposureStops".into(), ParameterValue::Number(1.0));

        let refusal = add_in_game_menu(&context, &game, &edited, &mut execution, &menu, &shaders);

        assert!(refusal.unwrap_err().contains("Apply the preset again"));
        assert_eq!(execution, prepared);
    }

    #[test]
    fn a_disabled_effect_whose_path_cannot_be_represented_is_not_written() {
        for (source, include) in [
            ("/library/quo\"te.fx", None),
            ("/library/new\nline.fx", None),
            ("relative.fx", None),
            ("/library/Fine.fx", Some("/includes/quo\"te")),
        ] {
            let (mut preset, mut shaders) = config_fixture();
            let mut hidden = shader(source).name("Hidden").build();
            hidden.include_paths = include.into_iter().map(PathBuf::from).collect();
            preset.effects.push(PresetEffect {
                enabled: false,
                ..effect(hidden.id)
            });
            let alias = reshade_alias(hidden.id);
            shaders.push(hidden);

            let config = generate_config(&preset, &shaders).unwrap().render();

            assert!(!config.contains(&alias), "{source:?} in\n{config}");
        }
        // A disabled LUT has no alias of its own; its file line is the evidence.
        let (mut preset, mut shaders) = config_fixture();
        let mut lut = shader("/luts/quo\"te.cube").name("Hidden LUT").build();
        lut.format = ShaderFormat::LutCube;
        preset.effects.push(PresetEffect {
            enabled: false,
            ..effect(lut.id)
        });
        shaders.push(lut);
        let config = generate_config(&preset, &shaders).unwrap().render();
        assert!(
            !config
                .lines()
                .any(|line| line.starts_with("lutFile") || line.starts_with("lut.")),
            "{config}"
        );
    }

    #[test]
    fn a_library_shader_whose_path_cannot_be_represented_is_not_offered() {
        let good = shader("/library/Good.fx").name("Good").build();
        let quoted = shader("/library/quo\"te.fx").name("Quoted").build();
        let textured = shader("/library/Textured.fx")
            .name("Textured")
            .textures(&["/textures/new\nline"])
            .build();

        let lines: Vec<String> = menu_lines(
            &ConfigLines::default(),
            None,
            &[],
            &[&good, &quoted, &textured],
        )
        .lines()
        .collect();

        assert!(
            lines.contains(&format!("basaltoLibrary = {}", reshade_alias(good.id))),
            "{lines:?}"
        );
        for hidden in [&quoted, &textured] {
            let alias = reshade_alias(hidden.id);
            assert!(!lines.iter().any(|line| line.contains(&alias)), "{lines:?}");
        }
    }

    #[test]
    fn a_disabled_lut_before_an_enabled_one_leaves_one_lut_file_and_one_alias() {
        let mut first = shader("/luts/First.cube").name("First").build();
        first.format = ShaderFormat::LutCube;
        let mut second = shader("/luts/Second.cube").name("Second").build();
        second.format = ShaderFormat::LutCube;
        let mut preset = preset([first.id, second.id]);
        preset.effects[0].enabled = false;
        let shaders = vec![first, second];

        let config = generate_config(&preset, &shaders).unwrap().render();

        let lut_files: Vec<_> = config
            .lines()
            .filter(|line| line.starts_with("lutFile"))
            .collect();
        assert_eq!(lut_files, ["lutFile = \"/luts/Second.cube\""], "{config}");
        assert!(config.lines().any(|line| line == "effects = lut"));
        assert!(
            config.lines().any(|line| line == "basaltoEffects = lut"),
            "{config}"
        );
        let labels: Vec<_> = config
            .lines()
            .filter(|line| line.starts_with("lut.label"))
            .collect();
        assert_eq!(labels, ["lut.label = \"Second\""], "{config}");
        assert_eq!(
            overlay_aliases(&preset.effects, &shader_map(&shaders)),
            [None, Some("lut".to_owned())]
        );
    }
}
