//! Opt-in runtime check of the Gamescope backend next to vkBasalt; never uses the
//! user's catalog. One preset with one included effect (Monochrome, default values)
//! is applied through Basalto's normal service in one of three scenarios:
//!
//! - `glxgears-gamescope`: an OpenGL program inside gamescope (vkBasalt cannot reach it);
//! - `vkcube-vkbasalt`: a Vulkan program through the included vkBasalt build;
//! - `vkcube-gamescope`: the same Vulkan program inside gamescope.
//!
//! Every scenario first prints how each backend evaluates the game and preset and the
//! prepared execution (command, environment, file copies), then launches, keeps the
//! program running for the given seconds and stops it. `0` seconds prints the plan only,
//! without writing files or launching. The caller captures the screen meanwhile (see
//! docs/evidence/GAMESCOPE_VALIDATION.md).
mod common;

use std::{error::Error, time::Duration};

use basalto_core::{
    application::{ApplyRequest, CatalogRepository, EvaluateRequest, PrepareRequest},
    domain::{
        BackendId, BackendPreference, Catalog, ExecutionEnvironment, Game, GameId, GraphicsApi,
        LaunchTarget, Preset, PresetId,
    },
};
use common::{effect, Bench};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let scenario = args.next().ok_or(
        "usage: gamescope_smoke <glxgears-gamescope|vkcube-vkbasalt|vkcube-gamescope> [seconds]",
    )?;
    let seconds: u64 = args.next().map_or(Ok(8), |value| value.parse())?;
    let bench = Bench::new("basalto-gamescope-")?;
    bench.enable_included_vkbasalt()?;
    let monochrome = common::named(&bench.included_effects()?, "Monochrome")?;

    let preset = Preset {
        id: PresetId::new(),
        name: "Monochrome check".into(),
        effects: vec![effect(monochrome.id)],
    };
    let program = |name: &str| {
        bench
            .context
            .find_executable(name)
            .ok_or(format!("{name} not found"))
    };
    let (name, launch_program, arguments, api, backend) = match scenario.as_str() {
        "glxgears-gamescope" => (
            "glxgears",
            program("glxgears")?,
            vec![],
            GraphicsApi::OpenGl,
            "gamescope",
        ),
        "vkcube-vkbasalt" => (
            "vkcube",
            program("vkcube")?,
            vec!["--wsi".into(), "xcb".into()],
            GraphicsApi::Vulkan,
            "vkbasalt",
        ),
        // `env -u` keeps a capture layer set by the caller out of the game, so a
        // capture of gamescope's output is not mixed with the game's own frames.
        "vkcube-gamescope" => (
            "vkcube",
            program("env")?,
            ["-u", "VK_INSTANCE_LAYERS", "vkcube", "--wsi", "xcb"]
                .map(String::from)
                .to_vec(),
            GraphicsApi::Vulkan,
            "gamescope",
        ),
        other => return Err(format!("unknown scenario {other}").into()),
    };
    let game = Game {
        id: GameId::new(),
        name: name.into(),
        launch_target: LaunchTarget::Command {
            program: launch_program,
            arguments,
            working_directory: None,
        },
        execution_environment: ExecutionEnvironment::Native,
        graphics_api: api,
        backend_preference: BackendPreference::Specific(BackendId::new(backend)?),
        assigned_preset_id: Some(preset.id),
    };
    let (game_id, preset_id) = (game.id, preset.id);
    bench.repository.save(&Catalog {
        games: vec![game],
        shaders: vec![monochrome],
        presets: vec![preset],
        ..Catalog::default()
    })?;
    let service = bench.post_processing_service();

    for candidate in ["vkbasalt", "gamescope"] {
        let result = service.evaluate(EvaluateRequest {
            game_id,
            preset_id,
            backend_id: BackendId::new(candidate)?,
        })?;
        let reasons: Vec<_> = result
            .issues
            .iter()
            .map(|issue| format!("{:?}: {}", issue.severity, issue.message))
            .collect();
        println!("{candidate}: {:?} {reasons:?}", result.level);
    }

    let plan = service.prepare(PrepareRequest {
        game_id,
        preset_id,
        backend_preference: None,
    })?;
    println!(
        "Prepared execution: {}",
        serde_json::to_string_pretty(&plan.execution)?
    );
    if seconds == 0 {
        return Ok(());
    }

    let launched = service.apply(ApplyRequest {
        game_id,
        preset_id,
        backend_preference: None,
        allow_partial: true,
    })?;
    println!(
        "Launched {name} through {} (pid {})",
        launched.backend_id.as_str(),
        launched.process_id
    );
    std::thread::sleep(Duration::from_secs(seconds));
    common::stop(launched.process_id);
    println!("Stopped; stderr: {}", launched.stderr_log_path.display());

    // Copies that live until the program exits are removed by the engine's monitor
    // thread, which only runs while this process does: wait for it.
    for copy in &plan.execution.file_copies {
        common::wait_until(Duration::from_secs(5), || Ok(!copy.destination.exists()))?;
        println!(
            "Copy {:?} after exit: {} ({})",
            copy.lifetime,
            if copy.destination.exists() {
                "still present"
            } else {
                "removed"
            },
            copy.destination.display()
        );
    }
    Ok(())
}
