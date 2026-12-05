//! Opt-in measurement of how long the managed vkBasalt layer takes to rebuild its
//! effect chain after a live update; never uses the user's catalog.
//!
//! Basalto launches vkcube through the managed build and sends unsaved edits to the
//! running game, one at a time. Each edit changes the Exposure value and cycles the
//! chain through one, two and three effects. The time is the layer's own: it reads
//! a monotonic clock before and after it rebuilds the chain and writes
//! "live reload: applied <config> in <n> ms" to the game's log. This program only
//! waits for that line after each edit and summarises the values.
//!
//! The caller supplies the display and the Vulkan driver through the environment
//! (see docs/LIVE_PARAMETERS.md).
mod common;

use std::{collections::BTreeMap, error::Error, path::Path, time::Duration};

use basalto_core::{
    application::{ApplyRequest, CatalogRepository, PostProcessingService},
    domain::{Catalog, ParameterValue, Preset, PresetEffect, PresetId},
};
use common::{effect, named, Bench};

const APPLIED: &str = "live reload: applied ";

fn main() -> Result<(), Box<dyn Error>> {
    let edits: usize = match std::env::args().nth(1) {
        Some(count) => count.parse()?,
        None => 30,
    };
    let bench = Bench::new("basalto-reload-timing-")?;
    bench.enable_included_vkbasalt()?;
    let included = bench.included_effects()?;
    let (exposure, monochrome, sepia) = (
        named(&included, "Exposure")?,
        named(&included, "Monochrome")?,
        named(&included, "Sepia")?,
    );

    let preset_id = PresetId::new();
    // One, two or three active effects; the Exposure value differs in every edit,
    // so no two consecutive configurations are equal.
    let chain = |effect_count: usize, edit: usize| {
        let mut effects = vec![PresetEffect {
            parameters: BTreeMap::from([(
                "BasaltoExposureStops".into(),
                ParameterValue::Number(-1.0 + 0.05 * edit as f64),
            )]),
            ..effect(exposure.id)
        }];
        for shader in [&monochrome, &sepia].into_iter().take(effect_count - 1) {
            effects.push(effect(shader.id));
        }
        Preset {
            id: preset_id,
            name: "Reload timing".into(),
            effects,
        }
    };
    let game = bench.vkcube(&["--wsi", "xcb"], preset_id)?;
    let game_id = game.id;
    bench.repository.save(&Catalog {
        games: vec![game],
        shaders: vec![exposure.clone(), monochrome.clone(), sepia.clone()],
        presets: vec![chain(1, 0)],
        ..Catalog::default()
    })?;
    let service = bench.post_processing_service();

    let launched = service.apply(ApplyRequest {
        game_id,
        preset_id,
        backend_preference: None,
        allow_partial: false,
    })?;
    println!("Launched vkcube (pid {})", launched.process_id);
    let log = launched.stderr_log_path.clone();
    let result = measure(&service, &log, edits, &chain);
    // The cube would otherwise spin until its window is closed.
    common::stop(launched.process_id);
    let samples = result?;

    println!("edit,effects,milliseconds");
    for (edit, (effect_count, milliseconds)) in samples.iter().enumerate() {
        println!("{},{effect_count},{milliseconds}", edit + 1);
    }
    for effect_count in 1..=3 {
        summarise(
            &format!("{effect_count} effect(s)"),
            samples
                .iter()
                .filter(|(count, _)| *count == effect_count)
                .map(|(_, milliseconds)| *milliseconds)
                .collect(),
        );
    }
    summarise(
        "all",
        samples
            .iter()
            .map(|(_, milliseconds)| *milliseconds)
            .collect(),
    );
    println!("vkcube stderr: {}", log.display());
    Ok(())
}

/// Sends `edits` unsaved edits and returns, for each, the number of active effects
/// and the rebuild time the layer logged for it.
fn measure(
    service: &PostProcessingService,
    log: &Path,
    edits: usize,
    chain: &dyn Fn(usize, usize) -> Preset,
) -> Result<Vec<(usize, u64)>, Box<dyn Error>> {
    // Let the game present its first frames before the first edit.
    wait_for_the_layer(|| Ok(applied_times(log)?.is_empty() && log.is_file()))?;
    std::thread::sleep(Duration::from_secs(3));
    let mut samples = Vec::with_capacity(edits);
    for edit in 1..=edits {
        let effect_count = edit % 3 + 1;
        let before = applied_times(log)?.len();
        service.apply_preset_draft_live(chain(effect_count, edit))?;
        wait_for_the_layer(|| Ok(applied_times(log)?.len() > before))?;
        let times = applied_times(log)?;
        if times.len() != before + 1 {
            return Err(format!(
                "edit {edit}: expected one rebuild, the layer logged {}",
                times.len() - before
            )
            .into());
        }
        samples.push((effect_count, times[before]));
        // The layer checks its configuration every 30 presented frames; the pause
        // keeps one edit from landing while the previous rebuild is still settling.
        std::thread::sleep(Duration::from_millis(500));
    }
    Ok(samples)
}

/// Every rebuild time in the layer's log, in order.
fn applied_times(log: &Path) -> Result<Vec<u64>, Box<dyn Error>> {
    if !log.is_file() {
        return Ok(Vec::new());
    }
    let mut times = Vec::new();
    for line in std::fs::read_to_string(log)?.lines() {
        let Some((_, rest)) = line.split_once(APPLIED) else {
            continue;
        };
        let Some(milliseconds) = rest
            .rsplit_once(" in ")
            .and_then(|(_, tail)| tail.strip_suffix(" ms"))
        else {
            continue;
        };
        times.push(milliseconds.trim().parse()?);
    }
    Ok(times)
}

fn wait_for_the_layer(
    done: impl FnMut() -> Result<bool, Box<dyn Error>>,
) -> Result<(), Box<dyn Error>> {
    common::wait_for("the layer", Duration::from_secs(20), done)
}

fn summarise(label: &str, mut values: Vec<u64>) {
    if values.is_empty() {
        return;
    }
    values.sort_unstable();
    let middle = values.len() / 2;
    let median = if values.len().is_multiple_of(2) {
        (values[middle - 1] + values[middle]) as f64 / 2.0
    } else {
        values[middle] as f64
    };
    println!(
        "{label}: n = {}, min {} ms, median {median} ms, max {} ms",
        values.len(),
        values[0],
        values[values.len() - 1]
    );
}
