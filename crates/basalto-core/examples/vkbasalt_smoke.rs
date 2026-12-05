//! Bounded native smoke run; does not touch the user's Basalto catalog or games.
//! See docs/evidence/NATIVE_SMOKE_TEST.md for setup and evidence limitations.
mod common;

use std::{
    error::Error,
    fs::{self, File},
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use basalto_core::{
    application::{CatalogRepository, PrepareRequest, StarterContentService},
    backends::VkBasaltBackend,
    domain::{
        BackendPreference, Catalog, ExecutionEnvironment, Game, GameId, GraphicsApi, LaunchTarget,
        PreparedExecution, Preset, PresetId, Shader, ShaderFormat, ShaderId, ShaderRequirements,
    },
};
use common::{effect, Bench};
use serde_json::json;
use sha2::{Digest, Sha256};

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let mut capture = false;
    let mut starter_template = None;
    let mut managed = false;
    for argument in &arguments {
        match argument.as_str() {
            "--capture-private-display" => capture = true,
            "--managed-backend" => managed = true,
            // Any id is accepted here: `StarterContentService::add` knows the
            // templates and refuses an unknown one.
            other => match other.strip_prefix("--starter-preset=") {
                Some(id) => starter_template = Some(id),
                None => return Err("Use scripts/test-native.sh --headless [--capture] [--managed-backend] [--starter-preset=<id>]".into()),
            },
        }
    }
    // vkBasalt is the only backend registered: the cube leaves the choice to
    // automatic selection, which must have nothing else to fall back on.
    let bench = Bench::with_backends("basalto-vulkan-smoke-", vec![Box::new(VkBasaltBackend)])?;
    let root = bench.root.clone();
    if managed {
        fs::write(
            root.join("managed-backend.json"),
            serde_json::to_vec_pretty(&bench.enable_included_vkbasalt()?)?,
        )?;
    }
    let cube = bench
        .context
        .find_executable("vkcube")
        .ok_or("vkcube is not on PATH")?;
    let source = include_bytes!("../../../fixtures/shaders/BasaltoMonochrome.fx");
    let source_path = root.join("BasaltoMonochrome.fx");
    fs::write(&source_path, source)?;
    let game_id = GameId::new();
    let shader_id = ShaderId::new();
    let preset_id = PresetId::new();
    let repository = bench.repository.clone();
    let mut catalog = Catalog {
        games: vec![Game {
            id: game_id,
            name: "Isolated Vulkan cube".into(),
            launch_target: LaunchTarget::Command {
                program: cube,
                arguments: vec!["--wsi".into(), "xcb".into(), "--c".into(), "10".into()],
                working_directory: Some(root.clone()),
            },
            execution_environment: ExecutionEnvironment::Native,
            graphics_api: GraphicsApi::Vulkan,
            backend_preference: BackendPreference::Automatic,
            assigned_preset_id: Some(preset_id),
        }],
        shaders: vec![Shader {
            id: shader_id,
            name: "Controlled monochrome".into(),
            source_path,
            format: ShaderFormat::ReshadeFx,
            include_paths: vec![],
            texture_paths: vec![],
            requirements: ShaderRequirements::default(),
        }],
        presets: vec![Preset {
            id: preset_id,
            name: "Controlled monochrome".into(),
            effects: vec![effect(shader_id)],
        }],
        ..Catalog::default()
    };
    if starter_template.is_some() {
        catalog.shaders.clear();
        catalog.presets.clear();
        catalog.games[0].assigned_preset_id = None;
    }
    repository.save(&catalog)?;
    let starter_library = bench.starter_library();
    // Relative to the evidence root, as the other paths in `result.json` are.
    let starter_manifest = starter_library
        .manifest_path()
        .strip_prefix(&root)?
        .to_string_lossy()
        .into_owned();
    let preset_id = if let Some(template_id) = starter_template {
        let starters = StarterContentService::new(
            repository.clone(),
            starter_library,
            bench.lifecycle.clone(),
        );
        let mut catalog = starters.add(Some(template_id))?;
        let id = catalog.presets[0].id;
        catalog.games[0].assigned_preset_id = Some(id);
        repository.save(&catalog)?;
        id
    } else {
        preset_id
    };
    let service = bench.post_processing_service();
    fs::write(
        root.join("backends.json"),
        serde_json::to_vec_pretty(&service.backends())?,
    )?;
    let prepared = service.prepare(PrepareRequest {
        game_id,
        preset_id,
        backend_preference: None,
    })?;
    fs::write(
        root.join("plan.json"),
        serde_json::to_vec_pretty(&prepared)?,
    )?;
    let plan = &prepared.execution;
    // This harness deliberately uses a synchronous, bounded runner, not the
    // desktop's detached execution engine. Preparation is the real service.
    if !plan.file_copies.is_empty() {
        return Err("unexpected file copies in smoke plan".into());
    }
    for generated in &plan.generated_files {
        if !generated
            .path
            .starts_with(root.join("app-data/generated/vkbasalt"))
        {
            return Err("unexpected generated output outside isolated data".into());
        }
        fs::create_dir_all(generated.path.parent().ok_or("missing output parent")?)?;
        fs::write(&generated.path, &generated.contents)?;
    }
    let mut baseline = cube_command(plan, &root, false, false);
    let baseline_code = run(&mut baseline, &root, "baseline")?;
    let mut effect = cube_command(plan, &root, true, false);
    let effect_code = run(&mut effect, &root, "effect")?;
    let log = fs::read_to_string(root.join("effect.stderr.log"))?;
    let passed = baseline_code == Some(0)
        && effect_code == Some(0)
        && log.contains("created ReshadeEffect")
        && log.contains("after draw")
        && !log.contains("vkBasalt err:");
    fs::write(
        root.join("result.json"),
        serde_json::to_vec_pretty(&json!({
            "baselineExitCode": baseline_code, "effectExitCode": effect_code,
            "shaderSha256": if starter_template.is_none() { Some(format!("{:x}", Sha256::digest(source))) } else { None },
            "starterTemplate": starter_template,
            "managedBackend": managed,
            "starterManifest": starter_template.map(|_| starter_manifest),
            "runtimeSmokePassed": passed, "visibleOutputVerified": false,
            "scope": "Real Basalto preparation; isolated synchronous runner; not desktop IPC or production execution",
        }))?,
    )?;
    if !passed {
        return Err(
            "runtime smoke failed; inspect retained logs (exit zero alone is insufficient)".into(),
        );
    }
    if capture {
        // The wrapper only allows this inside a fresh xvfb-run session. Never
        // point this developer-only option at the user's desktop display.
        capture_frame(&mut cube_command(plan, &root, false, true), &root, "before")?;
        capture_frame(&mut cube_command(plan, &root, true, true), &root, "after")?;
        fs::write(
            root.join("capture.json"),
            serde_json::to_vec_pretty(&json!({
                "before": "before.png", "after": "after.png",
                "method": "Private Xvfb root-window capture in separate bounded runs",
                "sameFrame": false, "visuallyReviewed": false,
                "captureRunsStoppedByHarness": true,
                "note": "Cube angles may differ. Capture files alone are not proof of a visible effect.",
            }))?,
        )?;
        println!(
            "Captured before.png and after.png for visual inspection; cube angles may differ."
        );
    }
    println!("Runtime smoke passed. Visible before/after and desktop workflow validation are still required.");
    Ok(())
}

fn cube_command(plan: &PreparedExecution, root: &Path, enabled: bool, capture: bool) -> Command {
    let mut command = Command::new(&plan.program);
    let mut arguments = plan.arguments.clone();
    if capture {
        // Keep this controlled cube alive long enough for a screen capture.
        // The fixture is fixed, not an arbitrary game command.
        arguments = vec!["--wsi".into(), "xcb".into(), "--c".into(), "100000".into()];
    }
    command
        .args(arguments)
        .current_dir(root)
        .env_remove("VKBASALT_LOG_FILE");
    if enabled {
        command
            .envs(&plan.environment)
            .env_remove("DISABLE_VKBASALT")
            .env("VKBASALT_LOG_LEVEL", "debug");
    } else {
        command
            .env_remove("ENABLE_VKBASALT")
            .env("DISABLE_VKBASALT", "1");
    }
    command
}

struct CapturedChild(Child);

impl Drop for CapturedChild {
    fn drop(&mut self) {
        // Only the child owned by this capture is stopped, even on failure.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn capture_frame(command: &mut Command, root: &Path, name: &str) -> Result<(), Box<dyn Error>> {
    command
        .stdout(Stdio::from(File::create(
            root.join(format!("{name}.stdout.log")),
        )?))
        .stderr(Stdio::from(File::create(
            root.join(format!("{name}.stderr.log")),
        )?));
    let mut child = CapturedChild(command.spawn()?);
    std::thread::sleep(Duration::from_millis(750));
    if child.0.try_wait()?.is_some() {
        return Err(format!("{name} cube exited before capture; inspect its logs").into());
    }
    let mut screenshot = Command::new("import");
    screenshot
        .args(["-window", "root"])
        .arg(root.join(format!("{name}.png")));
    if run(&mut screenshot, root, &format!("{name}-capture"))? != Some(0) {
        return Err(format!("{name} screen capture failed").into());
    }
    Ok(())
}

fn run(command: &mut Command, root: &Path, name: &str) -> Result<Option<i32>, Box<dyn Error>> {
    command
        .stdout(Stdio::from(File::create(
            root.join(format!("{name}.stdout.log")),
        )?))
        .stderr(Stdio::from(File::create(
            root.join(format!("{name}.stderr.log")),
        )?));
    let mut child = command.spawn()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status.code()),
            Ok(None) if start.elapsed() < Duration::from_secs(15) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(
                    format!("{name} timed out or could not be monitored: {result:?}").into(),
                );
            }
        }
    }
}
