//! Opt-in real-render qualification of the curated collection. Never uses user data.
mod common;

use basalto_core::{
    application::{CatalogRepository, StarterLibrary},
    domain::*,
    infrastructure::{starter_pack, JsonCatalogRepository},
};
use common::Bench;
use std::{
    collections::BTreeMap,
    sync::Arc,
    time::{Duration, Instant},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "defaults".into());
    if !matches!(mode.as_str(), "defaults" | "bounds") {
        return Err("Expected defaults or bounds".into());
    }
    let mut bench = Bench::new("basalto-common-effects-")?;
    let root = bench.root.clone();
    // The catalog this program writes for each case, under its own name.
    bench.repository = Arc::new(JsonCatalogRepository::new(root.join("test-catalog.json")));
    std::fs::write(
        root.join("backend.json"),
        serde_json::to_vec_pretty(&bench.enable_included_vkbasalt()?)?,
    )?;
    let library = bench.starter_library();
    library.materialize()?;
    let repository = bench.repository.clone();
    let service = bench.preview_service(library.clone());
    let mut records = Vec::new();
    for effect in starter_pack()
        .effects
        .iter()
        .filter(|effect| mode == "defaults" || !effect.parameters.is_empty())
    {
        let variants: &[&str] = if mode == "bounds" {
            &["minimum", "maximum"]
        } else {
            &["defaults"]
        };
        for variant in variants {
            let parameters: BTreeMap<_, _> = effect
                .parameters
                .iter()
                .map(|p| {
                    (
                        p.key.clone(),
                        ParameterValue::Number(match *variant {
                            "minimum" => p.min,
                            "maximum" => p.max,
                            _ => p.default,
                        }),
                    )
                })
                .collect();
            let preset = Preset {
                id: PresetId::new(),
                name: format!("{} — {variant}", effect.name),
                effects: vec![PresetEffect {
                    parameters: parameters.clone(),
                    ..common::effect(effect.id)
                }],
            };
            repository.save(&Catalog {
                shaders: library.shaders(),
                presets: vec![preset.clone()],
                ..Catalog::default()
            })?;
            let started = service.start(PreviewRequest {
                presentation: PreviewPresentation::Captured,
                scene: PreviewScene::Texture,
                preset: PreviewPreset::Saved(preset.id),
            })?;
            let deadline = Instant::now() + Duration::from_secs(50);
            loop {
                let status = service.status()?.ok_or("missing run status")?;
                if status.phase == PreviewPhase::Live
                    && status.baseline_frame >= 3
                    && status.applied_frame >= 3
                {
                    service.stop(started.id)?;
                }
                if !status.phase.is_active() {
                    if status.phase != PreviewPhase::Cancelled
                        || !status.baseline_ready
                        || !status.applied_ready
                    {
                        return Err(format!(
                            "{}: {:?}: {}",
                            preset.name, status.phase, status.message
                        )
                        .into());
                    }
                    println!(
                        "Rendered {}: {}",
                        preset.name,
                        status.evidence_directory.display()
                    );
                    records.push(serde_json::json!({ "shader": effect.name, "sha256": effect.sha256,
                        "variant": variant, "parameters": parameters, "run": status,
                        "scope": "Real backend pipeline/draw markers and captures; human visual review separate, not game or performance certification" }));
                    std::fs::write(
                        root.join("qualification.json"),
                        serde_json::to_vec_pretty(&records)?,
                    )?;
                    break;
                }
                if Instant::now() > deadline {
                    service.stop(started.id)?;
                    return Err("Qualification timeout; evidence retained".into());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
    service.shutdown();
    println!(
        "{} controlled cases completed; inspect retained captures.",
        records.len()
    );
    Ok(())
}
