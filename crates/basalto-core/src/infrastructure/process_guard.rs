//! Child processes Basalto supervises itself. Each has one owner that stops
//! and reaps it when the owner goes away, and every wait for one is bounded.
//! A launched game is not owned this way: `execution.rs` gives it to a monitor
//! thread and never stops it.
use std::{
    io,
    path::PathBuf,
    process::{Child, Command, ExitStatus, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

/// How often a bounded wait looks at its child.
const POLL: Duration = Duration::from_millis(20);
/// How long a child that was asked to end has before it is killed.
const TERMINATION_GRACE: Duration = Duration::from_secs(2);
/// How long the program that delivers that request may take.
const SIGNAL_DELIVERY_LIMIT: Duration = Duration::from_secs(1);

/// `Child::try_wait` with patience: looks at `child` until it has exited,
/// `limit` has passed or `cancel` is set. `Ok(None)` means it has not exited.
/// The child is left as it is; its owner decides what happens to it then.
pub(super) fn wait_bounded(
    child: &mut Child,
    limit: Duration,
    cancel: Option<&AtomicBool>,
) -> io::Result<Option<ExitStatus>> {
    let deadline = Instant::now() + limit;
    loop {
        if cancel.is_some_and(|cancel| cancel.load(Ordering::Acquire)) {
            return Ok(None);
        }
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        thread::sleep(POLL);
    }
}

/// Kills and reaps its child when dropped: on success, on a stop request and
/// on every error path. For a child that has nothing of its own to clean up.
pub(super) struct OwnedChild(pub(super) Child);
impl Drop for OwnedChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Owns a child that cleans up after itself when it ends, as an X server
/// removes its socket. When dropped, the child is first asked to end
/// (SIGTERM), is given `grace` to do so, and is killed only if it is still
/// running then. A killed child cannot clean up, so that is the last resort.
///
/// The request is sent by the system's `kill` program. The standard library
/// can only kill, this crate forbids `unsafe` code, and none of its
/// dependencies sends signals. Without that program the child is killed.
pub(super) struct GracefulChild {
    child: Child,
    kill_program: Option<PathBuf>,
    grace: Duration,
}

impl GracefulChild {
    pub(super) fn new(child: Child, kill_program: Option<PathBuf>) -> Self {
        Self {
            child,
            kill_program,
            grace: TERMINATION_GRACE,
        }
    }

    /// See `Child::try_wait`.
    pub(super) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }

    /// Whether the request to end was delivered.
    fn request_termination(&mut self) -> bool {
        // A process ID belongs to this child until the child is reaped, and
        // may be given to another process afterwards. Only a child seen
        // running here, not yet reaped, is signalled.
        if !matches!(self.child.try_wait(), Ok(None)) {
            return false;
        }
        let Some(program) = &self.kill_program else {
            return false;
        };
        let Ok(sender) = Command::new(program)
            .args(["-s", "TERM", &self.child.id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return false;
        };
        let mut sender = OwnedChild(sender);
        matches!(
            wait_bounded(&mut sender.0, SIGNAL_DELIVERY_LIMIT, None),
            Ok(Some(status)) if status.success()
        )
    }
}

impl Drop for GracefulChild {
    fn drop(&mut self) {
        if self.request_termination()
            && matches!(wait_bounded(&mut self.child, self.grace, None), Ok(Some(_)))
        {
            return;
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        infrastructure::detect_system_context,
        test_support::{report_skipped, wait_until},
    };
    use std::path::Path;

    #[test]
    fn a_bounded_wait_ends_on_exit_deadline_or_cancellation() {
        let cancel = AtomicBool::new(false);
        let mut ended = OwnedChild(Command::new("/bin/false").spawn().unwrap());
        let status = wait_bounded(&mut ended.0, Duration::from_secs(2), Some(&cancel)).unwrap();
        assert!(status.is_some_and(|status| !status.success()));

        let mut running = OwnedChild(Command::new("/bin/sleep").arg("10").spawn().unwrap());
        let waited = Instant::now();
        let at_deadline = wait_bounded(&mut running.0, Duration::from_millis(60), None).unwrap();
        assert!(at_deadline.is_none());
        assert!(waited.elapsed() >= Duration::from_millis(60));

        cancel.store(true, Ordering::Release);
        let waited = Instant::now();
        let cancelled = wait_bounded(&mut running.0, Duration::from_secs(10), Some(&cancel));
        assert!(cancelled.unwrap().is_none());
        assert!(waited.elapsed() < Duration::from_secs(5));
        // The wait left the child running; its owner stops it.
        assert!(running.0.try_wait().unwrap().is_none());
    }

    /// A shell that records in `directory` that it is `ready`, and that it
    /// was `asked` to end when it handles SIGTERM. With `obeys` unset it
    /// records the request and keeps running.
    fn shell(directory: &Path, obeys: bool) -> Child {
        let then = if obeys { "exit 0" } else { ":" };
        let child = Command::new("/bin/sh")
            .arg("-c")
            .arg(format!(
                "trap 'echo > asked; {then}' TERM; echo > ready; while :; do sleep 0.02; done"
            ))
            .current_dir(directory)
            .spawn()
            .unwrap();
        wait_until("the test shell to start", || {
            directory.join("ready").exists()
        });
        child
    }

    fn kill_program() -> Option<PathBuf> {
        detect_system_context(PathBuf::new()).find_executable("kill")
    }

    #[test]
    fn a_graceful_child_is_asked_to_end_and_not_killed_when_it_does() {
        let Some(kill) = kill_program() else {
            return report_skipped(
                "a_graceful_child_is_asked_to_end_and_not_killed_when_it_does",
                "the kill program is not installed",
            );
        };
        let directory = tempfile::tempdir().unwrap();
        let child = GracefulChild::new(shell(directory.path(), true), Some(kill));

        let stopping = Instant::now();
        drop(child);

        // Only a process that received SIGTERM, and was left alive to handle
        // it, can have written this file.
        assert!(directory.path().join("asked").exists());
        assert!(stopping.elapsed() < TERMINATION_GRACE);
    }

    #[test]
    fn a_child_that_does_not_end_when_asked_is_killed_after_the_grace_period() {
        let Some(kill) = kill_program() else {
            return report_skipped(
                "a_child_that_does_not_end_when_asked_is_killed_after_the_grace_period",
                "the kill program is not installed",
            );
        };
        let directory = tempfile::tempdir().unwrap();
        let grace = Duration::from_millis(500);
        let child = shell(directory.path(), false);
        let process = PathBuf::from(format!("/proc/{}", child.id()));
        let child = GracefulChild {
            child,
            kill_program: Some(kill),
            grace,
        };

        let stopping = Instant::now();
        drop(child);

        assert!(stopping.elapsed() >= grace);
        assert!(directory.path().join("asked").exists());
        // Reaped: the kernel has no entry left for it.
        assert!(!process.exists());
    }

    #[test]
    fn without_a_kill_program_or_once_reaped_the_child_is_not_signalled() {
        let directory = tempfile::tempdir().unwrap();
        let child = shell(directory.path(), true);
        let process = PathBuf::from(format!("/proc/{}", child.id()));

        drop(GracefulChild::new(child, None));

        assert!(!directory.path().join("asked").exists());
        assert!(!process.exists());

        // A child that has already ended is reaped by `try_wait`; dropping
        // its owner then starts no `kill` at all.
        let marker = directory.path().join("kill-was-run");
        let fake_kill = directory.path().join("kill");
        std::fs::write(
            &fake_kill,
            format!("#!/bin/sh\necho > {}\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(
            &fake_kill,
            std::os::unix::fs::PermissionsExt::from_mode(0o700),
        )
        .unwrap();
        let mut ended =
            GracefulChild::new(Command::new("/bin/true").spawn().unwrap(), Some(fake_kill));
        wait_until("the child to end", || ended.try_wait().unwrap().is_some());
        drop(ended);
        assert!(!marker.exists());
    }
}
