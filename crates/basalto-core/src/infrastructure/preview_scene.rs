//! One scene process of a preview and its supervision, shared by the two
//! presentations: frames captured from private displays (`preview_runtime.rs`)
//! and the native comparison window (`preview_window.rs`). A preview runs the
//! same fixed scene twice, without the preset and with it. This module builds
//! the scene's arguments, starts each of the two processes, keeps the evidence
//! of the start and says whether a running scene is still healthy. What a
//! fault means for the user depends on the presentation and the moment, so
//! the callers word it.
//!
//! The environment variables set here and the log lines read are vkBasalt's:
//! the bench is qualified for that backend only (`NativePreviewRuntime::new`).
use super::fs_guard::to_message;
use super::preview_runtime::{read_bounded, write_new, NativePreviewRuntime};
use super::process_guard::OwnedChild;
use super::{bundled_vkmark, LocalExecutionEngine};
use crate::domain::{ExecutionOutcome, PreparedExecution, PreviewScene};
use std::{
    ffi::OsString,
    fs,
    path::Path,
    process::{Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

/// How much a scene may write to its standard output, and how much of its log
/// is read.
const OUTPUT_LIMIT: u64 = 1024 * 1024;
/// How long a scene has to become ready after it started.
const READY_LIMIT: Duration = Duration::from_secs(10);
/// How often a runner that waits on a scene looks at it.
pub(super) const SUPERVISION_INTERVAL: Duration = Duration::from_millis(50);

/// How long a fixed scene renders and how large its window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SceneBounds {
    pub(super) seconds: u32,
    pub(super) width: u32,
    pub(super) height: u32,
}

impl SceneBounds {
    /// A captured preview: the size of its private display, and longer than
    /// the run takes to capture both views and sample them live.
    pub(super) const CAPTURED: Self = Self {
        seconds: 60,
        width: 800,
        height: 600,
    };
}

/// The command-line arguments of a fixed scene. The three vkmark scenes take
/// their duration and window size from `bounds`. vkcube has neither option: a
/// frame count bounds it, and it only ever runs captured.
pub(super) fn scene_arguments(scene: PreviewScene, bounds: SceneBounds) -> Vec<String> {
    let seconds = bounds.seconds;
    let benchmark = match scene {
        PreviewScene::Cube => {
            return ["--wsi", "xcb", "--c", "100000"]
                .map(str::to_owned)
                .to_vec()
        }
        PreviewScene::Texture => format!("texture:duration={seconds}:anisotropy=0"),
        PreviewScene::Shading => format!("shading:duration={seconds}:shading=phong"),
        PreviewScene::Desktop => format!("desktop:duration={seconds}"),
    };
    vec![
        "--winsys".into(),
        "xcb".into(),
        "--size".into(),
        format!("{}x{}", bounds.width, bounds.height),
        "--present-mode".into(),
        "fifo".into(),
        "--benchmark".into(),
        benchmark,
    ]
}

/// The arguments of a plan made for a captured vkmark scene, for other
/// `bounds`. The scene's own arguments are generated again, never edited, and
/// what follows them (the included tool's directories) is kept. `None` when
/// `arguments` do not begin with those of a fixed vkmark scene.
pub(super) fn rebound_scene_arguments(
    arguments: &[String],
    bounds: SceneBounds,
) -> Option<Vec<String>> {
    [
        PreviewScene::Texture,
        PreviewScene::Shading,
        PreviewScene::Desktop,
    ]
    .into_iter()
    .find_map(|scene| {
        let captured = scene_arguments(scene, SceneBounds::CAPTURED);
        let rest = arguments.strip_prefix(captured.as_slice())?;
        Some([scene_arguments(scene, bounds).as_slice(), rest].concat())
    })
}

/// Writes `value` as the new JSON file `name` in a session's evidence
/// directory. A file that is already there is an error; it is not replaced.
pub(super) fn write_evidence(
    root: &Path,
    name: &str,
    value: &impl serde::Serialize,
) -> Result<(), String> {
    write_new(
        &root.join(name),
        &serde_json::to_vec_pretty(value).map_err(to_message)?,
    )
}

/// What the supervision found wrong with a scene.
#[derive(Debug)]
pub(super) enum SceneFault {
    /// The scene ended. It is expected to render until it is stopped.
    Exited(ExitStatus),
    /// The backend wrote an error line to the log of the scene it is applied to.
    BackendError,
    /// A limit that was exceeded or an operating-system failure, already in
    /// words; also what the caller's own supervision reported.
    Other(String),
}

impl From<String> for SceneFault {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}

/// Starts the scenes of one preview run.
pub(super) struct SceneLauncher<'a> {
    engine: LocalExecutionEngine,
    /// Set only for the included scene tool, whose libraries are beside it.
    library_path: Option<OsString>,
    /// The session's evidence directory.
    root: &'a Path,
}

impl<'a> SceneLauncher<'a> {
    /// `program` is the scene program of the run's plan.
    pub(super) fn new(
        runtime: &NativePreviewRuntime,
        program: &Path,
        root: &'a Path,
    ) -> Result<Self, String> {
        let application_data = &runtime.context.application_data_directory;
        // Private loader search applies only to owned children of the included tool.
        let library_path = if bundled_vkmark::program(application_data).as_deref() == Some(program)
        {
            Some(private_library_path(
                &bundled_vkmark::root(application_data),
                std::env::var_os("LD_LIBRARY_PATH"),
            )?)
        } else {
            None
        };
        Ok(Self {
            engine: LocalExecutionEngine::new(runtime.writable_roots.clone(), root.join("logs")),
            library_path,
            root,
        })
    }

    /// Starts the scene of `plan` with the preset `applied`, or without it:
    /// the baseline is the same program with none of the plan's environment
    /// and files, and with the backend told to stay off. `present` adds what
    /// the presentation needs, such as the display to render to. The start is
    /// recorded in `applied-process.json` or `baseline-process.json`.
    pub(super) fn start(
        &self,
        plan: &PreparedExecution,
        applied: bool,
        present: impl FnOnce(&mut Command),
    ) -> Result<Scene, String> {
        let mut execution = plan.clone();
        if !applied {
            execution.environment.clear();
            execution.generated_files.clear();
            execution.file_copies.clear();
        }
        let (child, outcome) = self.engine.spawn_owned(&execution, |command| {
            if let Some(paths) = &self.library_path {
                command.env("LD_LIBRARY_PATH", paths);
            }
            command
                .stdin(Stdio::null())
                .env_remove("WAYLAND_DISPLAY")
                .env_remove("VKBASALT_LOG_FILE");
            if applied {
                command
                    .env_remove("DISABLE_VKBASALT")
                    .env("VKBASALT_LOG_LEVEL", "debug");
            } else {
                command
                    .env_remove("ENABLE_VKBASALT")
                    .env("DISABLE_VKBASALT", "1");
            }
            present(command);
        })?;
        // Owned before anything else can fail, so the process is always reaped.
        let scene = Scene {
            process: OwnedChild(child),
            outcome,
            applied,
        };
        let record = if applied {
            "applied-process.json"
        } else {
            "baseline-process.json"
        };
        write_evidence(self.root, record, &scene.outcome)?;
        Ok(scene)
    }
}

/// One running scene. Dropping it kills and reaps its process.
pub(super) struct Scene {
    process: OwnedChild,
    outcome: ExecutionOutcome,
    applied: bool,
}

impl Scene {
    /// One look at the scene: that it still runs, that its output is within
    /// bounds and that the backend reported no error. `Ok` says whether the
    /// scene is ready to be shown, which without the preset it is at once and
    /// with it once the backend has recorded a draw.
    pub(super) fn check(&mut self) -> Result<bool, SceneFault> {
        if let Some(exit) = self.process.0.try_wait().map_err(to_message)? {
            return Err(SceneFault::Exited(exit));
        }
        if fs::metadata(&self.outcome.stdout_log_path)
            .map_err(to_message)?
            .len()
            > OUTPUT_LIMIT
        {
            return Err(SceneFault::Other(
                "Preview stdout exceeded 1 MiB; stopped and retained.".into(),
            ));
        }
        let log = read_bounded(&self.outcome.stderr_log_path, OUTPUT_LIMIT)?;
        let text = String::from_utf8_lossy(&log);
        if self.applied && text.contains("vkBasalt err:") {
            return Err(SceneFault::BackendError);
        }
        Ok(!self.applied || backend_recorded_draw(&text))
    }

    /// Looks at the scene until it has run for `settle` and is ready (see
    /// `check`). `Ok(false)` when `READY_LIMIT` passes first. `supervise` runs
    /// before every look: the caller's stop request and its own failure
    /// conditions.
    pub(super) fn wait_until_ready(
        &mut self,
        settle: Duration,
        mut supervise: impl FnMut() -> Result<(), String>,
    ) -> Result<bool, SceneFault> {
        let started = Instant::now();
        loop {
            supervise()?;
            let ready = self.check()?;
            if ready && started.elapsed() >= settle {
                return Ok(true);
            }
            if started.elapsed() >= READY_LIMIT {
                return Ok(false);
            }
            thread::sleep(SUPERVISION_INTERVAL);
        }
    }
}

// vkBasalt 0.3.2.10 logs command recording, not GPU completion. Both FX and
// LUT effects are supported; the images still require visual interpretation.
fn backend_recorded_draw(log: &str) -> bool {
    (log.contains("vkBasalt debug: created ReshadeEffect")
        || log.contains("vkBasalt debug: created LutEffect"))
        && log.contains("vkBasalt debug: after draw")
        && log.contains("vkBasalt debug: wrote CommandBuffers")
}

/// `LD_LIBRARY_PATH` for a scene started from the included tool directory: that
/// directory first, then the inherited entries.
fn private_library_path(tool: &Path, inherited: Option<OsString>) -> Result<OsString, String> {
    let mut paths = vec![tool.to_path_buf()];
    if let Some(inherited) = inherited {
        paths.extend(std::env::split_paths(&inherited));
    }
    std::env::join_paths(paths)
        .map_err(|e| format!("Cannot represent the preview tool's library path: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::{BackendId, GeneratedFile, PreviewRequest},
        test_support::{context, wait_until},
    };
    use std::collections::BTreeMap;

    const WINDOW: SceneBounds = SceneBounds {
        seconds: 120,
        width: 560,
        height: 420,
    };

    #[test]
    fn fixed_scenes_use_structured_bounded_native_arguments() {
        assert_eq!(
            scene_arguments(PreviewScene::Cube, SceneBounds::CAPTURED),
            ["--wsi", "xcb", "--c", "100000"]
        );
        for (scene, benchmark) in [
            (PreviewScene::Texture, "texture:duration=60:anisotropy=0"),
            (PreviewScene::Shading, "shading:duration=60:shading=phong"),
            (PreviewScene::Desktop, "desktop:duration=60"),
        ] {
            let args = scene_arguments(scene, SceneBounds::CAPTURED);
            assert_eq!(
                args,
                [
                    "--winsys",
                    "xcb",
                    "--size",
                    "800x600",
                    "--present-mode",
                    "fifo",
                    "--benchmark",
                    benchmark
                ]
            );
            assert!(!args.iter().any(|a| a == "--run-forever"));
        }
        assert!(serde_json::from_str::<PreviewRequest>(
            r#"{"scene":"shell","preset":{"kind":"starter","id":"monochrome"}}"#
        )
        .is_err());
        assert!(serde_json::from_str::<PreviewRequest>(
            r#"{"scene":"cube","preset":{"kind":"starter","id":"monochrome"},"program":"/bin/sh"}"#
        )
        .is_err());
    }

    #[test]
    fn a_captured_plan_is_rebuilt_for_the_window_without_editing_argument_text() {
        // What `game()` adds after the scene's own arguments is kept as it is,
        // also where it looks like a scene option.
        let tail = ["--data-dir", "/data:duration=60", "--winsys-dir", "/tool"];
        for (scene, benchmark) in [
            (PreviewScene::Texture, "texture:duration=120:anisotropy=0"),
            (PreviewScene::Shading, "shading:duration=120:shading=phong"),
            (PreviewScene::Desktop, "desktop:duration=120"),
        ] {
            let mut captured = scene_arguments(scene, SceneBounds::CAPTURED);
            captured.extend(tail.map(str::to_owned));
            assert_eq!(
                rebound_scene_arguments(&captured, WINDOW).unwrap(),
                [
                    "--winsys",
                    "xcb",
                    "--size",
                    "560x420",
                    "--present-mode",
                    "fifo",
                    "--benchmark",
                    benchmark,
                    "--data-dir",
                    "/data:duration=60",
                    "--winsys-dir",
                    "/tool"
                ]
            );
        }
        // Anything else is not a fixed vkmark scene: the cube, other bounds,
        // other arguments.
        for other in [
            scene_arguments(PreviewScene::Cube, SceneBounds::CAPTURED),
            scene_arguments(PreviewScene::Texture, WINDOW),
            vec!["--size".into(), "800x600".into()],
            vec![],
        ] {
            assert_eq!(rebound_scene_arguments(&other, WINDOW), None);
        }
    }

    #[test]
    fn draw_detection_uses_actual_vkbasalt_fx_and_lut_log_messages() {
        for effect in ["ReshadeEffect", "LutEffect"] {
            let recorded = format!("vkBasalt debug: created {effect}\nvkBasalt debug: after draw\nvkBasalt debug: wrote CommandBuffers\n");
            assert!(backend_recorded_draw(&recorded));
            assert!(!backend_recorded_draw(&format!(
                "vkBasalt debug: created {effect}"
            )));
        }
        assert!(!backend_recorded_draw("createReshadeEffect recordDraw"));
        assert!(!backend_recorded_draw(
            "vkBasalt debug: after draw\nvkBasalt debug: wrote CommandBuffers"
        ));
    }

    #[test]
    fn an_unrepresentable_private_library_path_is_an_error_not_a_silent_omission() {
        let error = private_library_path(Path::new("/data:with-colon/tool"), None).unwrap_err();
        assert!(error.contains("library path"), "{error}");
        // The included tool's directory comes first, then the inherited entries.
        assert_eq!(
            private_library_path(Path::new("/data/tool"), Some("/opt/lib:/usr/lib".into())),
            Ok("/data/tool:/opt/lib:/usr/lib".into())
        );
    }

    /// A session directory and a runtime that may write below `generated` in it.
    fn bench() -> (tempfile::TempDir, NativePreviewRuntime) {
        let session = tempfile::tempdir().unwrap();
        let runtime = NativePreviewRuntime::new(
            context()
                .application_data(session.path().join("app-data"))
                .build(),
            vec![session.path().join("generated")],
            BackendId::new("qualified").unwrap(),
        );
        (session, runtime)
    }

    /// A plan whose "scene" is a shell script, run in the session directory.
    fn plan(session: &Path, script: &str) -> PreparedExecution {
        PreparedExecution {
            backend_id: BackendId::new("qualified").unwrap(),
            program: "/bin/sh".into(),
            arguments: vec!["-c".into(), script.into()],
            working_directory: Some(session.into()),
            environment: BTreeMap::from([("ENABLE_VKBASALT".into(), "1".into())]),
            generated_files: vec![GeneratedFile {
                path: session.join("generated/backend.conf"),
                contents: "configuration".into(),
            }],
            file_copies: vec![],
        }
    }

    const DRAW: &str = "vkBasalt debug: created ReshadeEffect\nvkBasalt debug: after draw\nvkBasalt debug: wrote CommandBuffers";

    #[test]
    fn the_baseline_runs_without_the_plan_and_the_applied_scene_with_it() {
        let (session, runtime) = bench();
        let root = session.path();
        let script = format!(
            r#"echo "$ENABLE_VKBASALT/$DISABLE_VKBASALT/$BASALTO_TEST_VIEW" > "$BASALTO_TEST_VIEW.env"; echo '{DRAW}' >&2; exec sleep 30"#
        );
        let plan = plan(root, &script);
        let launcher = SceneLauncher::new(&runtime, &plan.program, root).unwrap();
        assert!(launcher.library_path.is_none(), "not the included tool");

        let mut baseline = launcher
            .start(&plan, false, |command| {
                command.env("BASALTO_TEST_VIEW", "baseline");
            })
            .unwrap();
        assert!(matches!(
            baseline.wait_until_ready(Duration::ZERO, || Ok(())),
            Ok(true)
        ));
        assert!(!root.join("generated").exists(), "no file of the plan");
        // Its first command has run once it has written its log lines.
        wait_until("the test scene to start", || {
            fs::read_to_string(&baseline.outcome.stderr_log_path)
                .unwrap()
                .contains("wrote CommandBuffers")
        });

        let mut applied = launcher
            .start(&plan, true, |command| {
                command.env("BASALTO_TEST_VIEW", "applied");
            })
            .unwrap();
        assert!(matches!(
            applied.wait_until_ready(Duration::ZERO, || Ok(())),
            Ok(true)
        ));
        assert_eq!(
            fs::read_to_string(root.join("generated/backend.conf")).unwrap(),
            "configuration"
        );

        // Each scene saw the backend switched off or on, and what its
        // presentation added.
        let seen = |view: &str| fs::read_to_string(root.join(format!("{view}.env"))).unwrap();
        assert_eq!(seen("baseline"), "/1/baseline\n");
        assert_eq!(seen("applied"), "1//applied\n");
        for (scene, record) in [
            (&baseline, "baseline-process.json"),
            (&applied, "applied-process.json"),
        ] {
            let recorded: ExecutionOutcome =
                serde_json::from_slice(&fs::read(root.join(record)).unwrap()).unwrap();
            assert_eq!(recorded, scene.outcome);
            assert!(recorded.stderr_log_path.starts_with(root.join("logs")));
        }
        // The evidence of a start is never replaced.
        assert!(launcher.start(&plan, true, |_| {}).is_err());
    }

    #[test]
    fn a_scene_is_ready_only_after_a_recorded_draw_and_its_settle_time() {
        let (session, runtime) = bench();
        let root = session.path();
        let silent = plan(root, "exec sleep 30");
        let launcher = SceneLauncher::new(&runtime, &silent.program, root).unwrap();

        // Without the preset there is no draw to wait for, only the settle time.
        let mut baseline = launcher.start(&silent, false, |_| {}).unwrap();
        let started = Instant::now();
        let settle = Duration::from_millis(120);
        assert!(matches!(
            baseline.wait_until_ready(settle, || Ok(())),
            Ok(true)
        ));
        assert!(started.elapsed() >= settle);

        // With it, a scene that never draws is not ready, and the caller's own
        // supervision ends the wait in its words.
        let mut applied = launcher.start(&silent, true, |_| {}).unwrap();
        assert!(matches!(applied.check(), Ok(false)));
        let mut looks = 0;
        let stopped = applied.wait_until_ready(Duration::ZERO, || {
            looks += 1;
            if looks < 3 {
                Ok(())
            } else {
                Err("stopped by the caller".into())
            }
        });
        assert!(
            matches!(stopped, Err(SceneFault::Other(message)) if message == "stopped by the caller")
        );
    }

    #[test]
    fn a_scene_that_exits_overflows_or_reports_a_backend_error_is_a_typed_fault() {
        // A fault ends the wait as soon as it is seen, so `settle` only has
        // to be longer than a script needs to show its fault.
        let wait = |script: &str, applied: bool, settle: Duration| {
            let (session, runtime) = bench();
            let root = session.path();
            let plan = plan(root, script);
            let launcher = SceneLauncher::new(&runtime, &plan.program, root).unwrap();
            let mut scene = launcher.start(&plan, applied, |_| {}).unwrap();
            scene.wait_until_ready(settle, || Ok(()))
        };
        let long = Duration::from_secs(8);

        assert!(
            matches!(wait("exit 3", true, long), Err(SceneFault::Exited(exit)) if exit.code() == Some(3))
        );
        let failing = "echo 'vkBasalt err: shader' >&2; exec sleep 30";
        assert!(matches!(
            wait(failing, true, long),
            Err(SceneFault::BackendError)
        ));
        // The same line is not a fault of the scene the backend is off for.
        assert!(matches!(
            wait(failing, false, Duration::from_millis(300)),
            Ok(true)
        ));
        assert!(matches!(
            wait("head -c 1048577 /dev/zero; exec sleep 30", false, long),
            Err(SceneFault::Other(message)) if message == "Preview stdout exceeded 1 MiB; stopped and retained."
        ));
        assert!(matches!(
            wait("head -c 1048577 /dev/zero >&2; exec sleep 30", false, long),
            Err(SceneFault::Other(message)) if message.contains("exceeded its size limit")
        ));
    }
}
