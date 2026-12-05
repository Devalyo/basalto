//! Opt-in end-to-end check of live parameters; never uses the user's catalog.
//! Basalto launches vkcube through the managed vkBasalt build and, while the cube is
//! running, sends an unsaved edit that adds an effect, turns every effect off, and
//! finally saves a changed value. The caller supplies the display and frame capture
//! through the environment (see docs/LIVE_PARAMETERS.md).
mod common;

use std::{collections::BTreeMap, error::Error, path::PathBuf, time::Duration};

use basalto_core::{
    application::{ApplyRequest, CatalogRepository},
    domain::{Catalog, ParameterValue, Preset, PresetEffect, PresetId},
};
use common::{effect, named, Bench};

fn main() -> Result<(), Box<dyn Error>> {
    let capture = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("usage: live_parameters_smoke <VK_LAYER_MESA_screenshot output dir>")?,
    );
    let bench = Bench::new("basalto-live-")?;
    bench.enable_included_vkbasalt()?;
    let included = bench.included_effects()?;
    let (exposure, monochrome) = (
        named(&included, "Exposure")?,
        named(&included, "Monochrome")?,
    );

    let preset_id = PresetId::new();
    let exposure_at = |stops: f64| PresetEffect {
        parameters: BTreeMap::from([(
            "BasaltoExposureStops".into(),
            ParameterValue::Number(stops),
        )]),
        ..effect(exposure.id)
    };
    let preset = |effects: Vec<PresetEffect>| Preset {
        id: preset_id,
        name: "Live exposure".into(),
        effects,
    };
    let game = bench.vkcube(&["--wsi", "xcb", "--c", "1440"], preset_id)?;
    let game_id = game.id;
    bench.repository.save(&Catalog {
        games: vec![game],
        shaders: vec![exposure.clone(), monochrome.clone()],
        presets: vec![preset(vec![exposure_at(-1.5)])],
        ..Catalog::default()
    })?;
    let catalog = bench.catalog_service();
    let service = bench.post_processing_service();
    // Resolves once the screenshot layer has written this frame.
    let wait_for_frame = |name: &str| {
        let frame = capture.join(name);
        common::wait_for(frame.display(), Duration::from_secs(90), || {
            Ok(frame.is_file())
        })
    };

    let launched = service.apply(ApplyRequest {
        game_id,
        preset_id,
        backend_preference: None,
        allow_partial: false,
    })?;
    println!(
        "Launched vkcube (pid {}) at -1.5 stops",
        launched.process_id
    );
    wait_for_frame("240.png")?;
    let monochrome_effect = effect(monochrome.id);
    let added = service
        .apply_preset_draft_live(preset(vec![exposure_at(1.5), monochrome_effect.clone()]))?;
    println!(
        "Unsaved edit: +1.5 stops and Monochrome; sent to {:?}",
        added.games
    );
    wait_for_frame("600.png")?;
    let off = service.apply_preset_draft_live(preset(vec![
        PresetEffect {
            enabled: false,
            ..exposure_at(1.5)
        },
        PresetEffect {
            enabled: false,
            ..monochrome_effect
        },
    ]))?;
    println!("Unsaved edit: every effect off; sent to {:?}", off.games);
    wait_for_frame("960.png")?;
    catalog.save_preset(preset(vec![exposure_at(1.5)]))?;
    let live = service.apply_live(preset_id)?;
    println!("Saved +1.5 stops; live update sent to {:?}", live.games);
    wait_for_frame("1320.png")?;
    println!("vkcube stderr: {}", launched.stderr_log_path.display());
    Ok(())
}
