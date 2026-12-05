//! Optional real preview-service integration, isolated from normal application data.
mod common;

use basalto_core::domain::*;
use common::Bench;
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let scene = match args.next().as_deref() {
        None | Some("cube") => PreviewScene::Cube,
        Some("texture") => PreviewScene::Texture,
        Some("shading") => PreviewScene::Shading,
        Some("desktop") => PreviewScene::Desktop,
        _ => return Err("Expected cube, texture, shading or desktop".into()),
    };
    let mode = args.next();
    let template = args.next().unwrap_or_else(|| "monochrome".into());
    let window = mode.as_deref().is_some_and(|s| s.starts_with("window"));
    let cancel_run = matches!(
        mode.as_deref(),
        Some("cancel" | "cancel-live" | "window-cancel" | "window-close")
    );
    let cancel_live = mode.as_deref() == Some("cancel-live");
    let bench = Bench::new("basalto-preview-service-")?;
    let root = bench.root.clone();
    bench.enable_included_vkbasalt()?;
    let service = bench.preview_service(bench.starter_library());
    let started = service.start(PreviewRequest {
        presentation: if window {
            PreviewPresentation::NativeWindow
        } else {
            PreviewPresentation::Captured
        },
        scene,
        preset: PreviewPreset::Starter(template),
    })?;
    let deadline = Instant::now() + Duration::from_secs(90);
    let mut live_started = None;
    let mut baseline_frames = BTreeSet::new();
    let mut applied_frames = BTreeSet::new();
    loop {
        let status = service.status()?.ok_or("No status")?;
        if status.phase == PreviewPhase::Live && live_started.is_none() {
            live_started = Some(Instant::now());
            println!("LIVE: {}", status.evidence_directory.display());
        }
        if status.phase == PreviewPhase::Live && !window {
            use sha2::{Digest, Sha256};
            for (image, hashes) in [
                (PreviewImage::Baseline, &mut baseline_frames),
                (PreviewImage::Applied, &mut applied_frames),
            ] {
                let bytes = service.image(started.id, image)?;
                hashes.insert(format!("{:x}", Sha256::digest(bytes.as_bytes())));
            }
        }
        if (mode.as_deref() == Some("window-cancel")
            && live_started.is_some_and(|t| t.elapsed() > Duration::from_secs(5)))
            || (!window
                && cancel_run
                && ((!cancel_live && status.phase == PreviewPhase::Baseline)
                    || (cancel_live && baseline_frames.len() > 2 && applied_frames.len() > 2)))
        {
            service.stop(started.id)?;
        }
        if !status.phase.is_active() {
            println!(
                "Run {}: {:?}; frames {}/{}; {}",
                status.id,
                status.phase,
                status.baseline_frame,
                status.applied_frame,
                status.message
            );
            if status.phase
                != if cancel_run {
                    PreviewPhase::Cancelled
                } else {
                    PreviewPhase::Complete
                }
            {
                return Err(status.message.into());
            }
            if !window && !cancel_run && (!status.baseline_ready || !status.applied_ready) {
                return Err("Missing capture".into());
            }
            if !window
                && (!cancel_run || cancel_live)
                && (baseline_frames.len() < 2 || applied_frames.len() < 2)
            {
                return Err("Motion was not observed in both views".into());
            }
            println!(
                "Distinct live frame hashes: baseline {}, applied {}",
                baseline_frames.len(),
                applied_frames.len()
            );
            std::fs::write(
                root.join("motion.json"),
                serde_json::to_vec_pretty(&serde_json::json!({
                    "runId": status.id, "phase": status.phase, "baselineDistinctFrames": baseline_frames.len(),
                    "appliedDistinctFrames": applied_frames.len(), "scene": scene,
                    "presentation": status.presentation,
                    "scope": if window { "Direct native presentation; no captures/FPS proof" } else { "Distinct captured frame hashes, not FPS or visual correctness proof" }
                }))?,
            )?;
            break;
        }
        if Instant::now() >= deadline {
            service.stop(started.id)?;
            return Err("Preview service deadline exceeded".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    service.shutdown();
    if root.join("catalog.json").exists() {
        return Err("Preview unexpectedly wrote a catalog".into());
    }
    Ok(())
}
