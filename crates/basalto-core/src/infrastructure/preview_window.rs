//! Direct native presentation. No display IDs, executables or capture paths from IPC.
use super::fs_guard::to_message;
use super::{
    bundled_vkmark,
    preview_runtime::{checkpoint, new_file, read_bounded},
    preview_scene::{
        rebound_scene_arguments, write_evidence, SceneBounds, SceneFault, SceneLauncher,
        SUPERVISION_INTERVAL,
    },
    process_guard::OwnedChild,
    NativePreviewRuntime,
};
use crate::domain::*;
use serde::Deserialize;
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

/// How long a scene shown in the window renders: longer than the run takes to
/// start both scenes and show them live.
const SCENE_SECONDS: u32 = 120;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Surfaces {
    original: u32,
    applied: u32,
    width: u32,
    height: u32,
}
impl Surfaces {
    fn parse(line: &str) -> Result<Self, String> {
        let surfaces: Self = serde_json::from_str(line).map_err(to_message)?;
        if surfaces.original == 0
            || surfaces.applied == 0
            || surfaces.original == surfaces.applied
            || !(240..=2240).contains(&surfaces.width)
            || surfaces.height.checked_mul(4) != Some(surfaces.width * 3)
        {
            return Err("Invalid native comparison surface geometry/identity.".into());
        }
        Ok(surfaces)
    }
}

// Window-close is cancellation, not rendering success. An unexpected helper
// exit (including exit zero without a close message) is a failure.
fn host_checkpoint(host: &mut OwnedChild, root: &Path, cancel: &AtomicBool) -> Result<(), String> {
    checkpoint(cancel)?;
    let output = read_bounded(&root.join("window.stdout.log"), 2048)?;
    if String::from_utf8_lossy(&output)
        .lines()
        .any(|line| line == "closed")
    {
        cancel.store(true, Ordering::Release);
        return checkpoint(cancel);
    }
    read_bounded(&root.join("window.stderr.log"), 1024 * 1024)?;
    if let Some(exit) = host.0.try_wait().map_err(to_message)? {
        return Err(format!("Comparison window exited unexpectedly: {exit}. Inspect window.stderr.log or choose captured mode."));
    }
    Ok(())
}

/// A scene fault in this presentation's words.
fn scene_fault(fault: SceneFault) -> String {
    match fault {
        SceneFault::Exited(exit) => {
            format!("Preview scene exited unexpectedly: {exit}. Inspect retained logs.")
        }
        SceneFault::BackendError => {
            "Backend reported a rendering/shader error. Inspect applied logs.".into()
        }
        SceneFault::Other(message) => message,
    }
}

pub(super) fn run(
    runtime: &NativePreviewRuntime,
    plan: &PreparedExecution,
    root: &Path,
    title: &str,
    cancel: &AtomicBool,
    progress: &dyn Fn(PreviewProgress),
) -> Result<String, String> {
    if plan.backend_id != runtime.backend {
        return Err("This native preview is qualified for vkBasalt only.".into());
    }
    if bundled_vkmark::program(&runtime.context.application_data_directory).as_ref()
        != Some(&plan.program)
    {
        return Err("The comparison window requires an included vkmark scene; use captured mode for vkcube.".into());
    }
    checkpoint(cancel)?;
    let launcher = SceneLauncher::new(runtime, &plan.program, root)?;
    let helper = bundled_vkmark::root(&runtime.context.application_data_directory)
        .join("basalto-preview-window");
    bundled_vkmark::check_loadable(&helper, None, "choose captured mode")?;
    let mut host = OwnedChild(
        Command::new(helper)
            .arg(title)
            .env("GDK_BACKEND", "x11")
            .env("DISABLE_VKBASALT", "1")
            .env_remove("ENABLE_VKBASALT")
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::piped())
            .stdout(new_file(&root.join("window.stdout.log"))?)
            .stderr(new_file(&root.join("window.stderr.log"))?)
            .spawn()
            .map_err(to_message)?,
    );
    let mut control = host.0.stdin.take().ok_or("Missing window control pipe")?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let surfaces = loop {
        host_checkpoint(&mut host, root, cancel)?;
        let bytes = read_bounded(&root.join("window.stdout.log"), 2048)?;
        if let Some(end) = bytes.iter().position(|b| *b == b'\n') {
            break Surfaces::parse(std::str::from_utf8(&bytes[..end]).map_err(to_message)?)?;
        }
        if Instant::now() >= deadline {
            return Err("Comparison window startup timed out.".into());
        }
        thread::sleep(Duration::from_millis(25));
    };
    // The plan was made before the window existed: the scene now gets the
    // size of the surfaces it is shown in, and the window's duration.
    let mut plan = plan.clone();
    plan.arguments = rebound_scene_arguments(
        &plan.arguments,
        SceneBounds {
            seconds: SCENE_SECONDS,
            width: surfaces.width,
            height: surfaces.height,
        },
    )
    .ok_or("Missing fixed scene size")?;
    write_evidence(root, "plan.json", &plan)?;
    // Declared after host: scenes are killed/reaped before their parent surfaces.
    let mut scenes = Vec::new();
    for (applied, phase, parent) in [
        (false, PreviewPhase::Baseline, surfaces.original),
        (true, PreviewPhase::Applied, surfaces.applied),
    ] {
        host_checkpoint(&mut host, root, cancel)?;
        if applied {
            control.write_all(b"applied\n").map_err(to_message)?;
        }
        progress(PreviewProgress {
            phase,
            baseline_frame: 0,
            applied_frame: 0,
        });
        // DISPLAY and XAUTHORITY are kept: this is a visible window, never a capture.
        let mut scene = launcher.start(&plan, applied, |command| {
            command.env("BASALTO_PREVIEW_PARENT", parent.to_string());
        })?;
        let ready = scene
            .wait_until_ready(Duration::from_secs(1), || {
                host_checkpoint(&mut host, root, cancel)
            })
            .map_err(scene_fault)?;
        if !ready {
            return Err("No confirmed backend draw before timeout. Inspect retained logs.".into());
        }
        scenes.push(scene);
    }
    control.write_all(b"live\n").map_err(to_message)?;
    progress(PreviewProgress {
        phase: PreviewPhase::Live,
        baseline_frame: 0,
        applied_frame: 0,
    });
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        host_checkpoint(&mut host, root, cancel)?;
        for scene in &mut scenes {
            scene.check().map_err(scene_fault)?;
        }
        // Supervision cadence only; Vulkan presentation runs independently.
        thread::sleep(SUPERVISION_INTERVAL);
    }
    Ok("Native comparison finished after 60 seconds. Processes reaped; plan and logs retained. No images captured. Animation was independent; this is not a performance benchmark.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::preview_runtime::write_new;
    #[test]
    fn native_surface_handshake_is_typed_and_bounded() {
        assert!(Surfaces::parse(r#"{"original":1,"applied":2,"width":560,"height":420}"#).is_ok());
        for bad in [
            r#"{"original":1,"applied":1,"width":560,"height":420}"#,
            r#"{"original":0,"applied":2,"width":560,"height":420}"#,
            r#"{"original":1,"applied":2,"width":9999,"height":420}"#,
            r#"{"original":1,"applied":2,"width":560,"height":421}"#,
            r#"{"original":1,"applied":2,"width":560,"height":420,"command":"x"}"#,
        ] {
            assert!(Surfaces::parse(bad).is_err());
        }
        assert!(
            Surfaces::parse(r#"{"original":1,"applied":2,"width":560,"height":4294967295}"#)
                .is_err()
        );
    }

    #[test]
    fn window_close_cancels_but_unexpected_exit_fails() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        write_new(&root.join("window.stdout.log"), b"closed\n").unwrap();
        write_new(&root.join("window.stderr.log"), b"").unwrap();
        let cancel = AtomicBool::new(false);
        let mut host = OwnedChild(Command::new("sleep").arg("5").spawn().unwrap());
        assert!(host_checkpoint(&mut host, root, &cancel).is_err());
        assert!(cancel.load(Ordering::Acquire));
        drop(host);
        std::fs::write(root.join("window.stdout.log"), b"").unwrap();
        let cancel = AtomicBool::new(false);
        host = OwnedChild(Command::new("true").spawn().unwrap());
        host.0.wait().unwrap();
        assert!(host_checkpoint(&mut host, root, &cancel)
            .unwrap_err()
            .contains("unexpectedly"));
        assert!(!cancel.load(Ordering::Acquire));
    }
}
