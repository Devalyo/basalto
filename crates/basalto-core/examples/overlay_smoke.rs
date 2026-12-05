//! Opt-in end-to-end check of the in-game overlay; never uses the user's catalog.
//! Basalto launches vkcube through the managed vkBasalt build with a three-effect
//! preset (one disabled) and a second preset, "Warm". When the cube runs, it creates
//! `<dir>/ready`; the caller drives the overlay with real key events and creates
//! `<dir>/keys-done`. Basalto imports the in-game changes and saves them. It then
//! creates `<dir>/saved` and waits for `<dir>/keys2-done`: the caller switches to
//! "Warm" in the game and adds an effect from the library. Basalto imports that,
//! assigns "Warm" to the game and saves it, and finally turns every effect off.
//! The caller supplies the display, key input and frame capture (see docs/OVERLAY.md).
mod common;

use std::{
    error::Error,
    path::{Path, PathBuf},
    time::Duration,
};

use basalto_core::{
    application::{ApplyRequest, CatalogRepository},
    domain::{Catalog, Preset, PresetEffect, PresetId},
};
use common::{effect, named, Bench};

fn main() -> Result<(), Box<dyn Error>> {
    let signals = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("usage: overlay_smoke <directory for ready/keys-done files>")?,
    );
    let bench = Bench::new("basalto-overlay-")?;
    bench.enable_included_vkbasalt()?;
    let included = bench.included_effects()?;
    let shaders = vec![
        named(&included, "Exposure")?,
        named(&included, "Monochrome")?,
        named(&included, "Vignette")?,
        named(&included, "Sepia")?,
    ];
    let preset_id = PresetId::new();
    let preset = Preset {
        id: preset_id,
        name: "Overlay check".into(),
        effects: shaders[..3]
            .iter()
            .map(|shader| PresetEffect {
                enabled: shader.name != "Monochrome",
                ..effect(shader.id)
            })
            .collect(),
    };
    let warm = Preset {
        id: PresetId::new(),
        name: "Warm".into(),
        effects: vec![effect(shaders[3].id)],
    };
    let warm_id = warm.id;
    let game = bench.vkcube(
        &[
            "--wsi", "xcb", "--c", "3200", "--width", "1280", "--height", "720",
        ],
        preset_id,
    )?;
    let game_id = game.id;
    let repository = bench.repository.clone();
    repository.save(&Catalog {
        games: vec![game],
        shaders,
        presets: vec![preset, warm],
        ..Catalog::default()
    })?;
    let catalog = bench.catalog_service();
    let service = bench.post_processing_service();

    let launched = service.apply(ApplyRequest {
        game_id,
        preset_id,
        backend_preference: None,
        allow_partial: false,
    })?;
    println!("Launched vkcube (pid {})", launched.process_id);
    wait_for(&launched.stderr_log_path, "overlay: enabled")?;
    std::thread::sleep(Duration::from_secs(2));
    std::fs::write(signals.join("ready"), "")?;
    wait_for_file(&signals.join("keys-done"))?;
    std::thread::sleep(Duration::from_secs(1));

    let changes = service
        .in_game_changes(game_id)?
        .ok_or("the overlay reported no in-game changes")?;
    println!("Changed in game: {}", changes.summary.join("; "));
    catalog.save_preset(changes.preset)?;
    let live = service.apply_live(preset_id)?;
    println!("Saved to the preset; live update sent to {:?}", live.games);
    if service.in_game_changes(game_id)?.is_some() {
        return Err("in-game changes remain after saving".into());
    }
    println!("In-game changes after saving: none");
    std::fs::write(signals.join("saved"), "")?;
    wait_for_file(&signals.join("keys2-done"))?;
    std::thread::sleep(Duration::from_secs(1));

    let changes = service
        .in_game_changes(game_id)?
        .ok_or("the overlay reported no switch")?;
    println!("Changed in game: {}", changes.summary.join("; "));
    if changes.preset.id != warm_id {
        return Err("the game did not switch to Warm".into());
    }
    let mut game = repository.load()?.games[0].clone();
    game.assigned_preset_id = Some(warm_id);
    catalog.save_game(game)?;
    catalog.save_preset(changes.preset)?;
    let live = service.apply_live(warm_id)?;
    println!(
        "Assigned and saved Warm; live update sent to {:?}",
        live.games
    );
    if service.in_game_changes(game_id)?.is_some() {
        return Err("in-game changes remain after saving".into());
    }
    std::fs::write(signals.join("switched"), "")?;
    std::thread::sleep(Duration::from_secs(3));

    let mut unassigned = repository.load()?;
    unassigned.games[0].assigned_preset_id = None;
    repository.save(&unassigned)?;
    let off = service.apply_game_live(game_id)?;
    println!("Preset set to None; effects off in {:?}", off.games);
    std::fs::write(signals.join("off"), "")?;
    std::thread::sleep(Duration::from_secs(3));
    println!("vkcube stderr: {}", launched.stderr_log_path.display());
    Ok(())
}

/// Waits for a signal file the caller creates.
fn wait_for_file(path: &Path) -> Result<(), Box<dyn Error>> {
    common::wait_for(path.display(), Duration::from_secs(120), || {
        Ok(path.exists())
    })
}

/// Waits for `line` in the game's log.
fn wait_for(log: &Path, line: &str) -> Result<(), Box<dyn Error>> {
    let what = format!("{line:?} in {}", log.display());
    common::wait_for(what, Duration::from_secs(90), || {
        Ok(std::fs::read_to_string(log).is_ok_and(|text| text.contains(line)))
    })
}
