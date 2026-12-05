//! Fixed native scenes and private-display capture. No personal-display capture API.
use super::fs_guard::to_message;
use super::preview_scene::{
    scene_arguments, write_evidence, Scene, SceneBounds, SceneFault, SceneLauncher,
};
use super::process_guard::{wait_bounded, GracefulChild, OwnedChild};
use super::{bundled_payloads_supported, bundled_vkmark};
use crate::application::PreviewRuntime;
use crate::domain::*;
use base64::Engine;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

pub struct NativePreviewRuntime {
    pub(super) context: SystemContext,
    pub(super) writable_roots: Vec<PathBuf>,
    pub(super) backend: BackendId,
}
impl NativePreviewRuntime {
    /// `backend` is the one backend this bench is qualified for; a plan made by
    /// any other is refused. The composition root passes the same
    /// `backends::native_preview_backend()` it gives `PreviewService`. The
    /// bench is written for that backend's mechanism: the environment
    /// variables it sets and the log lines it reads are vkBasalt's, so
    /// qualifying another backend means extending the bench, not only passing
    /// another id.
    pub fn new(context: SystemContext, writable_roots: Vec<PathBuf>, backend: BackendId) -> Self {
        Self {
            context,
            writable_roots,
            backend,
        }
    }
    fn tool(&self, name: &str) -> Result<PathBuf, String> {
        self.context.find_executable(name).ok_or_else(|| format!("Missing preview tool: {name}. Install it using your distribution's software manager, then refresh."))
    }
    /// Starts the private display one view of a captured preview renders to.
    fn start_display(
        &self,
        root: &Path,
        phase: PreviewPhase,
        cancel: &AtomicBool,
    ) -> Result<PrivateDisplay, String> {
        PrivateDisplay::start(
            &self.tool("Xvfb")?,
            self.context.find_executable("kill"),
            root,
            phase,
            cancel,
        )
    }
}

impl PreviewRuntime for NativePreviewRuntime {
    fn window_missing(&self) -> Vec<String> {
        let mut missing = Vec::new();
        if !bundled_payloads_supported() {
            missing.push("The native window requires the included Linux x86-64/glibc scene tool. Choose captured mode on other platforms.".into());
        }
        if std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
            missing.push(
                "Open Basalto in an X11/XWayland graphical session, or choose captured mode."
                    .into(),
            );
        }
        missing
    }
    fn run_window(
        &self,
        plan: &PreparedExecution,
        root: &Path,
        title: &str,
        cancel: &AtomicBool,
        progress: &dyn Fn(PreviewProgress),
    ) -> Result<String, String> {
        super::preview_window::run(self, plan, root, title, cancel, progress)
    }
    fn tool_info(&self) -> Option<PreviewToolInfo> {
        bundled_payloads_supported().then(|| PreviewToolInfo {
            revision: bundled_vkmark::REVISION.into(),
            directory: bundled_vkmark::root(&self.context.application_data_directory),
            notices: include_str!("../../assets/preview/vkmark/NOTICES.txt").into(),
        })
    }
    fn scenes(&self) -> Vec<PreviewSceneInfo> {
        [
            (
                PreviewScene::Texture,
                "Texture detail",
                "Moving color-pattern cube: edges and fine surface detail.",
                "vkmark",
            ),
            (
                PreviewScene::Shading,
                "Shaded knot",
                "Lit geometry: gradients, highlights and contrast.",
                "vkmark",
            ),
            (
                PreviewScene::Desktop,
                "Desktop scene",
                "Layered imagery and color: useful for saturation and monochrome.",
                "vkmark",
            ),
            (
                PreviewScene::Cube,
                "Vulkan cube",
                "Small fallback scene for checking that effects render.",
                "vkcube",
            ),
        ]
        .into_iter()
        .map(|(id, name, description, tool)| PreviewSceneInfo {
            id,
            name: name.into(),
            description: description.into(),
            tool: if tool == "vkmark" && bundled_payloads_supported() {
                "vkmark · included".into()
            } else {
                tool.into()
            },
            program: if tool == "vkmark" {
                bundled_vkmark::program(&self.context.application_data_directory)
                    .or_else(|| self.context.find_executable(tool))
            } else {
                self.context.find_executable(tool)
            },
        })
        .collect()
    }
    fn missing(&self) -> Vec<String> {
        let mut missing = Vec::new();
        if !cfg!(target_os = "linux") {
            missing.push("This preview runner currently supports Linux only.".into());
        }
        for (name, hint) in [
            ("Xvfb", "Xvfb (private display)"),
            ("import", "ImageMagick (capture)"),
        ] {
            if self.context.find_executable(name).is_none() {
                missing.push(format!(
                    "Install {hint} with your distribution's software manager."
                ));
            }
        }
        if self.scenes().iter().all(|s| s.program.is_none()) {
            missing.push(
                "Install vkmark for varied scenes, or Vulkan tools (vkcube) for the fallback."
                    .into(),
            );
        }
        missing
    }
    fn session_directory(&self, id: uuid::Uuid) -> PathBuf {
        self.context
            .application_data_directory
            .join("previews")
            .join(id.to_string())
    }
    fn create_session(&self, id: uuid::Uuid) -> Result<PathBuf, String> {
        let app = &self.context.application_data_directory;
        if !app.is_absolute() || app.components().any(|c| c == Component::ParentDir) {
            return Err("Preview root must be absolute without traversal.".into());
        }
        fs::create_dir_all(app).map_err(to_message)?;
        let parent = app.join("previews");
        match fs::symlink_metadata(&parent) {
            Ok(meta) if meta.is_dir() => (),
            Ok(_) => {
                return Err(
                    "Preview directory is redirected or invalid; preserve it for inspection."
                        .into(),
                )
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&parent).map_err(to_message)?
            }
            Err(e) => return Err(to_message(e)),
        }
        let root = self.session_directory(id);
        fs::create_dir(&root).map_err(to_message)?;
        Ok(root)
    }
    fn game(&self, scene: PreviewScene, id: uuid::Uuid, root: &Path) -> Result<Game, String> {
        let mut arguments = scene_arguments(scene, SceneBounds::CAPTURED);
        if scene != PreviewScene::Cube && bundled_payloads_supported() {
            let tool = bundled_vkmark::materialize(&self.context.application_data_directory)?;
            for binary in ["vkmark", "xcb.so"] {
                bundled_vkmark::check_loadable(
                    &tool.join(binary),
                    Some(&tool),
                    "choose the Vulkan cube scene in captured mode",
                )?;
            }
            arguments.extend([
                "--data-dir".into(),
                tool.join("data").to_string_lossy().into_owned(),
                "--winsys-dir".into(),
                tool.to_string_lossy().into_owned(),
            ]);
        }
        let info = self
            .scenes()
            .into_iter()
            .find(|s| s.id == scene)
            .expect("fixed scene");
        Ok(Game {
            id: GameId(id),
            name: format!("Preview: {}", info.name),
            launch_target: LaunchTarget::Command {
                program: info.program.ok_or_else(|| {
                    format!(
                        "{} is not installed; choose an available scene or install it and refresh.",
                        info.tool
                    )
                })?,
                arguments,
                working_directory: Some(root.to_owned()),
            },
            execution_environment: ExecutionEnvironment::Native,
            graphics_api: GraphicsApi::Vulkan,
            backend_preference: BackendPreference::Automatic,
            assigned_preset_id: None,
        })
    }
    fn run(
        &self,
        plan: &PreparedExecution,
        root: &Path,
        cancel: &AtomicBool,
        progress: &dyn Fn(PreviewProgress),
    ) -> Result<String, String> {
        // Qualification is explicit. Other adapters need their own baseline/log policy.
        if plan.backend_id != self.backend {
            return Err("This preview runtime is qualified for native vkBasalt only.".into());
        }
        checkpoint(cancel)?;
        write_evidence(root, "plan.json", plan)?;
        let capture = self.tool("import")?;
        let launcher = SceneLauncher::new(self, &plan.program, root)?;
        let mut views = Vec::new();
        let mut frames = PreviewProgress {
            phase: PreviewPhase::Baseline,
            baseline_frame: 0,
            applied_frame: 0,
        };
        for (applied, phase, image) in [
            (false, PreviewPhase::Baseline, PreviewImage::Baseline),
            (true, PreviewPhase::Applied, PreviewImage::Applied),
        ] {
            checkpoint(cancel)?;
            frames.phase = phase;
            progress(frames);
            // Declared before its scene: on a stop or an error here, the scene
            // is dropped first, as in a `View`.
            let display = self.start_display(root, phase, cancel)?;
            let mut scene = launcher.start(plan, applied, |command| {
                command
                    .env("DISPLAY", &display.name)
                    .env_remove("XAUTHORITY")
                    .env_remove("BASALTO_PREVIEW_PARENT");
            })?;
            // Wait for real scene readiness, not merely a successful spawn.
            let ready = scene
                .wait_until_ready(Duration::from_secs(2), || checkpoint(cancel))
                .map_err(|fault| fault_before_capture(phase, fault))?;
            if !ready {
                return Err("No confirmed backend draw before timeout. Check shader, driver and runtime logs.".into());
            }
            let mut view = View {
                scene,
                display,
                image,
            };
            view.capture(&capture, root, cancel, &mut frames)?;
            progress(frames);
            views.push(view);
        }
        frames.phase = PreviewPhase::Live;
        progress(frames);
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            let tick = Instant::now();
            for view in &mut views {
                checkpoint(cancel)?;
                view.check_live()?;
                view.capture(&capture, root, cancel, &mut frames)?;
                progress(frames);
            }
            // Capture/IPC rate is not the scene's Vulkan rendering rate.
            while tick.elapsed() < Duration::from_millis(167) {
                checkpoint(cancel)?;
                thread::sleep(Duration::from_millis(10));
            }
        }
        Ok("Live comparison finished; final frames retained. Backend effect/command-recording markers observed. Frames are not synchronized and this is not a performance benchmark.".into())
    }
    fn image(&self, id: uuid::Uuid, image: PreviewImage) -> Result<String, String> {
        let root = self.session_directory(id);
        verify_session_directory(&root)?;
        let bytes = read_bounded(&root.join(image.file_name()), 8 * 1024 * 1024)?;
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("Invalid preview image.".into());
        }
        Ok(format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ))
    }
    fn diagnostics(&self, id: uuid::Uuid) -> String {
        let root = self.session_directory(id);
        if verify_session_directory(&root).is_err() {
            return "No readable preview evidence directory.".into();
        }
        let mut output = String::new();
        for name in [
            "window.stdout.log",
            "window.stderr.log",
            "Baseline-display.stderr.log",
            "Applied-display.stderr.log",
            "baseline-process.json",
            "applied-process.json",
        ] {
            if let Ok(bytes) = read_prefix(&root.join(name), 32 * 1024) {
                output.push_str(&format!("\n{name}\n{}\n", String::from_utf8_lossy(&bytes)));
            }
        }
        let logdir = root.join("logs");
        if fs::symlink_metadata(&logdir).is_ok_and(|m| m.is_dir()) {
            if let Ok(entries) = fs::read_dir(&logdir) {
                for entry in entries.take(8).flatten() {
                    let path = entry.path();
                    if let Ok(bytes) = read_prefix(&path, 16 * 1024) {
                        output.push_str(&format!(
                            "\n{} (first 16 KiB)\n{}\n",
                            entry.file_name().to_string_lossy(),
                            String::from_utf8_lossy(&bytes)
                        ));
                    }
                }
            }
        }
        output
    }
    fn record_result(&self, status: &PreviewStatus) -> Result<(), String> {
        let root = self.session_directory(status.id);
        if !root.is_dir() {
            return Ok(());
        }
        // A status that cannot be written as JSON is left unrecorded.
        let Ok(bytes) = serde_json::to_vec_pretty(status) else {
            return Ok(());
        };
        write_new(&root.join("result.json"), &bytes)
    }
}

/// One side of a captured comparison. The fields are dropped in this order,
/// on success, stop and errors: the scene ends before the display it renders to.
struct View {
    scene: Scene,
    display: PrivateDisplay,
    image: PreviewImage,
}
impl View {
    /// That the display and the scene of a view being sampled live are healthy.
    fn check_live(&mut self) -> Result<(), String> {
        const EXITED: &str = "A live preview process exited unexpectedly; inspect retained logs.";
        if self
            .display
            .process
            .try_wait()
            .map_err(to_message)?
            .is_some()
        {
            return Err(EXITED.into());
        }
        match self.scene.check() {
            Ok(_) => Ok(()),
            Err(SceneFault::Exited(_)) => Err(EXITED.into()),
            Err(SceneFault::BackendError) => {
                Err("Backend reported an error during live preview; inspect retained logs.".into())
            }
            Err(SceneFault::Other(message)) => Err(message),
        }
    }
    /// Publishes the view's current frame and counts it in `frames`.
    fn capture(
        &mut self,
        capture: &Path,
        root: &Path,
        cancel: &AtomicBool,
        frames: &mut PreviewProgress,
    ) -> Result<(), String> {
        capture_frame(capture, &self.display.name, root, self.image, cancel)?;
        match self.image {
            PreviewImage::Baseline => frames.baseline_frame += 1,
            PreviewImage::Applied => frames.applied_frame += 1,
        }
        Ok(())
    }
}

/// A fault of the scene of `phase` found before its first capture.
fn fault_before_capture(phase: PreviewPhase, fault: SceneFault) -> String {
    match fault {
        SceneFault::Exited(exit) => {
            format!("{phase:?} scene exited before capture: {exit}. Inspect retained logs.")
        }
        SceneFault::BackendError => {
            "Backend reported a rendering/shader error. Inspect applied logs.".into()
        }
        SceneFault::Other(message) => message,
    }
}

/// One private X display: an `Xvfb` that chooses a free display number itself
/// (`-displayfd`) and reports it in `<phase>-display-number.txt`. Dropping it
/// stops the server by asking it to end, so that it removes its socket from
/// `/tmp/.X11-unix`; a killed server would leave the socket behind.
struct PrivateDisplay {
    process: GracefulChild,
    /// The display as clients name it, for example `:7`.
    name: String,
}
impl PrivateDisplay {
    /// `kill_program` delivers the request to end; see `GracefulChild`.
    fn start(
        xvfb: &Path,
        kill_program: Option<PathBuf>,
        root: &Path,
        phase: PreviewPhase,
        cancel: &AtomicBool,
    ) -> Result<Self, String> {
        let display_file = root.join(format!("{phase:?}-display-number.txt"));
        let display_log = format!("{phase:?}-display.stderr.log");
        // One screen of the size the captured scenes render at.
        let SceneBounds { width, height, .. } = SceneBounds::CAPTURED;
        let mut command = Command::new(xvfb);
        command
            .args(["-displayfd", "1", "-screen", "0"])
            .arg(format!("{width}x{height}x24"))
            .args(["-nolisten", "tcp", "-ac"])
            .stdin(Stdio::null())
            .stdout(new_file(&display_file)?)
            .stderr(new_file(&root.join(&display_log))?);
        let mut process = GracefulChild::new(command.spawn().map_err(to_message)?, kill_program);
        let deadline = Instant::now() + Duration::from_secs(5);
        let name = loop {
            checkpoint(cancel)?;
            if let Some(exit) = process.try_wait().map_err(to_message)? {
                return Err(format!(
                    "Private display exited: {exit}. Inspect {display_log}."
                ));
            }
            if let Ok(bytes) = read_bounded(&display_file, 32) {
                if let Ok(number) = String::from_utf8_lossy(&bytes).trim().parse::<u16>() {
                    break format!(":{number}");
                }
            }
            if Instant::now() >= deadline {
                return Err("Private display startup timed out.".into());
            }
            thread::sleep(Duration::from_millis(40));
        };
        Ok(Self { process, name })
    }
}

fn capture_frame(
    capture: &Path,
    display: &str,
    root: &Path,
    image: PreviewImage,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let temporary = root.join(format!("{}.pending.png", image.file_name()));
    // Reserve a private, fresh name; never follow an existing redirected file.
    drop(new_file(&temporary)?);
    let mut shot = Command::new(capture);
    shot.args(["-display", display, "-window", "root"])
        .arg(&temporary)
        .env("DISPLAY", display)
        .env_remove("XAUTHORITY")
        .env_remove("WAYLAND_DISPLAY")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut shot = OwnedChild(shot.spawn().map_err(to_message)?);
    let code = wait_for_capture(&mut shot.0, cancel, Duration::from_secs(5))?;
    if !code.success() {
        return Err(format!(
            "Private capture failed: {code}. Check ImageMagick permissions/dependencies."
        ));
    }
    publish_capture(&temporary, &root.join(image.file_name()), cancel)
}

fn publish_capture(
    temporary: &Path,
    destination: &Path,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let bytes = read_bounded(temporary, 8 * 1024 * 1024)?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("Capture did not produce a PNG image.".into());
    }
    checkpoint(cancel)?;
    // Readers see either complete frame, never a partially written PNG.
    fs::rename(temporary, destination).map_err(to_message)
}

fn verify_session_directory(root: &Path) -> Result<(), String> {
    for path in [root.parent().ok_or("Invalid preview path")?, root] {
        if !fs::symlink_metadata(path).map_err(to_message)?.is_dir() {
            return Err("Preview directory was redirected; preserved.".into());
        }
    }
    Ok(())
}
pub(crate) fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    new_file(path)?.write_all(bytes).map_err(to_message)
}
pub(super) fn new_file(path: &Path) -> Result<File, String> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(to_message)
}
fn read_prefix(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    if !fs::symlink_metadata(path).map_err(to_message)?.is_file() {
        return Err("Preview file was redirected or invalid.".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(to_message)?
        .take(limit)
        .read_to_end(&mut bytes)
        .map_err(to_message)?;
    Ok(bytes)
}
pub(super) fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let bytes = read_prefix(path, limit + 1)?;
    if bytes.len() as u64 > limit {
        return Err(
            "Preview output exceeded its size limit; stopped and retained for inspection.".into(),
        );
    }
    Ok(bytes)
}
pub(super) fn checkpoint(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Acquire) {
        Err("Preview stopped by request.".into())
    } else {
        Ok(())
    }
}
/// The exit status of the capture tool, or why there is none. The tool keeps
/// running; its owner stops it.
fn wait_for_capture(
    child: &mut Child,
    cancel: &AtomicBool,
    limit: Duration,
) -> Result<std::process::ExitStatus, String> {
    match wait_bounded(child, limit, Some(cancel)).map_err(to_message)? {
        Some(exit) => Ok(exit),
        None => {
            checkpoint(cancel)?;
            Err("Preview subprocess timed out.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn live_publish_preserves_last_frame_on_invalid_or_cancelled_capture() {
        let tmp = tempfile::tempdir().unwrap();
        let last = tmp.path().join("baseline.png");
        let pending = tmp.path().join("pending.png");
        let old = b"\x89PNG\r\n\x1a\nold fixture";
        fs::write(&last, old).unwrap();
        fs::write(&pending, b"incomplete").unwrap();
        assert!(publish_capture(&pending, &last, &AtomicBool::new(false)).is_err());
        fs::write(&pending, b"\x89PNG\r\n\x1a\nnew fixture").unwrap();
        assert!(publish_capture(&pending, &last, &AtomicBool::new(true)).is_err());
        assert_eq!(fs::read(&last).unwrap(), old);
    }
    #[test]
    fn live_publish_atomically_replaces_the_frame_without_changing_open_readers() {
        let tmp = tempfile::tempdir().unwrap();
        let last = tmp.path().join("baseline.png");
        let pending = tmp.path().join("pending.png");
        fs::write(&last, b"old frame").unwrap();
        let mut reader = File::open(&last).unwrap();
        let next = b"\x89PNG\r\n\x1a\nnext fixture";
        fs::write(&pending, next).unwrap();
        publish_capture(&pending, &last, &AtomicBool::new(false)).unwrap();
        let mut previous = Vec::new();
        reader.read_to_end(&mut previous).unwrap();
        assert_eq!(previous, b"old frame");
        assert_eq!(fs::read(last).unwrap(), next);
        assert!(!pending.exists());
    }

    use super::*;
    use std::collections::BTreeMap;
    fn runtime(path: &Path) -> NativePreviewRuntime {
        NativePreviewRuntime::new(
            crate::test_support::context()
                .application_data(path)
                .build(),
            vec![],
            BackendId::new("qualified").unwrap(),
        )
    }
    #[test]
    fn a_plan_from_a_backend_the_bench_is_not_qualified_for_is_refused_before_any_work() {
        let temp = tempfile::tempdir().unwrap();
        let runtime = runtime(temp.path());
        let plan = PreparedExecution {
            backend_id: BackendId::new("another").unwrap(),
            program: "/bin/true".into(),
            arguments: vec![],
            working_directory: None,
            environment: BTreeMap::new(),
            generated_files: vec![],
            file_copies: vec![],
        };
        let cancel = AtomicBool::new(false);

        let captured = runtime.run(&plan, temp.path(), &cancel, &|_| {});
        let window = runtime.run_window(&plan, temp.path(), "title", &cancel, &|_| {});

        assert!(captured.unwrap_err().contains("qualified for"));
        assert!(window.unwrap_err().contains("qualified for"));
        // Neither mode wrote its plan or started a process.
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }
    #[test]
    fn missing_tools_are_read_only_and_explainable() {
        let temp = tempfile::tempdir().unwrap();
        let r = runtime(temp.path());
        assert_eq!(
            r.missing().len(),
            if bundled_payloads_supported() { 2 } else { 3 }
        );
        assert_eq!(r.scenes().len(), 4);
        assert_eq!(
            r.scenes().iter().filter(|s| s.program.is_some()).count(),
            if bundled_payloads_supported() { 3 } else { 0 }
        );
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
        assert!(r
            .game(PreviewScene::Cube, uuid::Uuid::new_v4(), temp.path())
            .is_err());
    }
    #[test]
    fn sessions_are_exclusive_and_image_reads_are_bounded() {
        let temp = tempfile::tempdir().unwrap();
        let r = runtime(temp.path());
        let id = uuid::Uuid::new_v4();
        let root = r.create_session(id).unwrap();
        assert!(r.create_session(id).is_err());
        assert!(r.image(id, PreviewImage::Baseline).is_err());
        fs::write(root.join("baseline.png"), b"not a PNG").unwrap();
        assert!(r.image(id, PreviewImage::Baseline).is_err());
        fs::write(root.join("small.log"), b"12345").unwrap();
        assert!(read_bounded(&root.join("small.log"), 4).is_err());
        assert_eq!(read_prefix(&root.join("small.log"), 4).unwrap(), b"1234");
    }
    #[test]
    fn redirected_preview_directories_and_images_fail_closed() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        symlink(outside.path(), temp.path().join("previews")).unwrap();
        let r = runtime(temp.path());
        assert!(r.create_session(uuid::Uuid::new_v4()).is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
        fs::remove_file(temp.path().join("previews")).unwrap();
        let id = uuid::Uuid::new_v4();
        let root = r.create_session(id).unwrap();
        let target = outside.path().join("private.png");
        fs::write(&target, b"\x89PNG\r\n\x1a\nsecret").unwrap();
        symlink(&target, root.join("baseline.png")).unwrap();
        assert!(r.image(id, PreviewImage::Baseline).is_err());
    }
    #[test]
    fn oversized_display_diagnostics_keep_a_bounded_prefix() {
        let temp = tempfile::tempdir().unwrap();
        let r = runtime(temp.path());
        let id = uuid::Uuid::new_v4();
        let root = r.create_session(id).unwrap();
        fs::write(
            root.join("Baseline-display.stderr.log"),
            "Display failed\n".repeat(4096),
        )
        .unwrap();
        let diagnostics = r.diagnostics(id);
        assert!(diagnostics.contains("Display failed"));
        assert!(diagnostics.len() < 33 * 1024);
    }

    #[test]
    fn relative_or_traversing_session_roots_are_rejected() {
        for path in ["relative", "/tmp/preview/../outside"] {
            assert!(runtime(Path::new(path))
                .create_session(uuid::Uuid::new_v4())
                .is_err());
        }
    }
    /// Starts a private display as a captured preview does and stops it the
    /// same way. The only socket it looks at is the one of the display it
    /// started, whose number that display reported itself.
    #[test]
    fn stopping_a_private_display_removes_its_socket() {
        let evidence = tempfile::tempdir().unwrap();
        // The host's tools, found as the desktop application finds them.
        let runtime = NativePreviewRuntime::new(
            crate::infrastructure::detect_system_context(evidence.path().into()),
            vec![],
            BackendId::new("qualified").unwrap(),
        );
        for (tool, name) in [("Xvfb", "Xvfb"), ("kill", "the kill program")] {
            if runtime.context.find_executable(tool).is_none() {
                return crate::test_support::report_skipped(
                    "stopping_a_private_display_removes_its_socket",
                    &format!("{name} is not installed"),
                );
            }
        }
        let display = runtime
            .start_display(
                evidence.path(),
                PreviewPhase::Baseline,
                &AtomicBool::new(false),
            )
            .unwrap();
        let number = display.name.strip_prefix(':').unwrap();
        let socket = PathBuf::from(format!("/tmp/.X11-unix/X{number}"));
        assert!(
            fs::symlink_metadata(&socket).is_ok(),
            "the display it started has no socket at {}",
            socket.display()
        );

        drop(display);

        assert!(
            fs::symlink_metadata(&socket).is_err(),
            "a stopped private display left its socket behind: {}",
            socket.display()
        );
    }
    #[test]
    fn subprocess_wait_handles_exit_timeout_and_cancellation() {
        let flag = AtomicBool::new(false);
        let mut child = OwnedChild(Command::new("/bin/false").spawn().unwrap());
        assert!(
            !wait_for_capture(&mut child.0, &flag, Duration::from_secs(2))
                .unwrap()
                .success()
        );
        let mut child = OwnedChild(Command::new("/bin/sleep").arg("10").spawn().unwrap());
        assert!(
            wait_for_capture(&mut child.0, &flag, Duration::from_millis(20))
                .unwrap_err()
                .contains("timed out")
        );
        flag.store(true, Ordering::Release);
        assert!(
            wait_for_capture(&mut child.0, &flag, Duration::from_secs(2))
                .unwrap_err()
                .contains("stopped")
        );
        child.0.kill().unwrap();
        child.0.wait().unwrap();
        assert!(child.0.try_wait().unwrap().is_some());
    }
}
