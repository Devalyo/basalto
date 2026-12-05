use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Instant,
};

use super::fs_guard::{publish, to_message, Placement};
use crate::application::ExecutionEngine;
use crate::domain::{CopyLifetime, ExecutionOutcome, LaunchStatus, PreparedExecution, ProcessExit};

pub struct LocalExecutionEngine {
    writable_roots: Vec<PathBuf>,
    log_directory: PathBuf,
    /// Destinations of `UntilExit` copies and how many running launches use each.
    temporary_copies: TemporaryCopies,
    /// Status of the processes this engine started, by process ID.
    launches: Launches,
}

type TemporaryCopies = Arc<Mutex<BTreeMap<PathBuf, usize>>>;
type Launches = Arc<Mutex<BTreeMap<u32, LaunchStatus>>>;

/// Ended launches kept for status queries; older ones are forgotten.
const KEPT_EXITED_LAUNCHES: usize = 64;

/// Locks one of the engine's maps, also after a thread panicked while holding
/// the lock. The bookkeeping has to go on then: a launch that never left
/// "running", or a copy that was never removed, would be worse than going on
/// with the map as that thread left it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn record_exit(launches: &Launches, process_id: u32, exit: ProcessExit) {
    let mut launches = lock(launches);
    launches.insert(process_id, LaunchStatus::Exited(exit));
    let exited: Vec<u32> = launches
        .iter()
        .filter(|(_, status)| matches!(status, LaunchStatus::Exited(_)))
        .map(|(id, _)| *id)
        .collect();
    // Process IDs carry no age, so any surplus of ended launches may go; this one stays.
    for id in exited.into_iter().filter(|id| *id != process_id) {
        if launches.len() <= KEPT_EXITED_LAUNCHES {
            break;
        }
        launches.remove(&id);
    }
}

fn process_exit(status: Option<std::process::ExitStatus>, started: Instant) -> ProcessExit {
    use std::os::unix::process::ExitStatusExt;
    ProcessExit {
        elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        code: status.and_then(|status| status.code()),
        signal: status.and_then(|status| status.signal()),
    }
}

/// Holds `UntilExit` copies for one launch. Dropping it (when the process has
/// exited, or when the launch failed) removes each copy no other launch still uses.
struct CopyLease {
    copies: Vec<(PathBuf, PathBuf)>,
    counts: TemporaryCopies,
}

impl CopyLease {
    /// `copies` holds (managed root, destination) pairs that were already checked.
    fn acquire(counts: &TemporaryCopies, copies: Vec<(PathBuf, PathBuf)>) -> Self {
        let mut active = lock(counts);
        for (_, destination) in &copies {
            *active.entry(destination.clone()).or_default() += 1;
        }
        Self {
            copies,
            counts: Arc::clone(counts),
        }
    }
}

impl Drop for CopyLease {
    fn drop(&mut self) {
        let mut active = lock(&self.counts);
        for (root, destination) in &self.copies {
            let remaining = active.get_mut(destination).map(|count| {
                *count -= 1;
                *count
            });
            if remaining == Some(0) {
                active.remove(destination);
                remove_managed_file(root, destination);
            }
        }
    }
}

/// Best-effort removal of a copy Basalto wrote: only a regular file whose parent
/// still resolves inside its managed root. A missing file is not an error, since
/// the user may have removed it.
fn remove_managed_file(root: &Path, path: &Path) {
    let inside_root = match (path.parent().map(fs::canonicalize), fs::canonicalize(root)) {
        (Some(Ok(parent)), Ok(root)) => parent.starts_with(root),
        _ => false,
    };
    let regular_file = fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file());
    if inside_root && regular_file {
        let _ = fs::remove_file(path);
    }
}

impl LocalExecutionEngine {
    pub fn new(mut writable_roots: Vec<PathBuf>, log_directory: PathBuf) -> Self {
        writable_roots.push(log_directory.clone());
        writable_roots.sort();
        writable_roots.dedup();
        Self {
            writable_roots,
            log_directory,
            temporary_copies: TemporaryCopies::default(),
            launches: Launches::default(),
        }
    }

    /// Checks every `UntilExit` destination before anything is written, so a launch
    /// can never remove a file outside Basalto-managed directories.
    fn lease_temporary_copies(&self, execution: &PreparedExecution) -> Result<CopyLease, String> {
        let copies = execution
            .file_copies
            .iter()
            .filter(|copy| copy.lifetime == CopyLifetime::UntilExit)
            .map(|copy| {
                self.managed_root_for(&copy.destination)
                    .map(|root| (root.to_path_buf(), copy.destination.clone()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(CopyLease::acquire(&self.temporary_copies, copies))
    }

    /// `until_exit_copies` is false when no process will be started: nothing would
    /// own such a copy, so it is not written.
    fn materialize(
        &self,
        execution: &PreparedExecution,
        until_exit_copies: bool,
    ) -> Result<(), String> {
        for generated in &execution.generated_files {
            self.prepare_destination(&generated.path)?;
            publish(
                &generated.path,
                generated.contents.as_bytes(),
                Placement::Replace,
                None,
            )?;
        }
        for file_copy in &execution.file_copies {
            if file_copy.lifetime == CopyLifetime::UntilExit && !until_exit_copies {
                continue;
            }
            self.prepare_destination(&file_copy.destination)?;
            if !file_copy.source.is_file() {
                return Err(format!(
                    "shader source {} does not exist or is not a regular file",
                    file_copy.source.display()
                ));
            }
            atomic_copy(&file_copy.source, &file_copy.destination)?;
        }
        Ok(())
    }

    fn managed_root_for<'a>(&'a self, path: &Path) -> Result<&'a Path, String> {
        if !path.is_absolute() {
            return Err(format!(
                "refusing to write to a relative managed path: {}",
                path.display()
            ));
        }
        if path
            .components()
            .any(|component| component == Component::ParentDir)
        {
            return Err(format!("refusing path containing '..': {}", path.display()));
        }
        self.writable_roots
            .iter()
            .filter(|root| {
                root.is_absolute() && path.starts_with(root.as_path()) && path != root.as_path()
            })
            .max_by_key(|root| root.components().count())
            .map(PathBuf::as_path)
            .ok_or_else(|| {
                format!(
                    "refusing to write outside Basalto-managed directories: {}",
                    path.display()
                )
            })
    }

    fn prepare_destination(&self, path: &Path) -> Result<(), String> {
        let root = self.managed_root_for(path)?;
        fs::create_dir_all(root).map_err(to_message)?;
        let canonical_root = fs::canonicalize(root).map_err(to_message)?;
        let relative_parent = path
            .strip_prefix(root)
            .map_err(to_message)?
            .parent()
            .ok_or_else(|| format!("output path {} has no managed parent", path.display()))?;
        let mut current = root.to_path_buf();
        for component in relative_parent.components() {
            let Component::Normal(name) = component else {
                return Err(format!(
                    "refusing invalid managed path component in {}",
                    path.display()
                ));
            };
            current.push(name);
            match fs::symlink_metadata(&current) {
                Ok(metadata) if metadata.file_type().is_symlink() => {
                    return Err(format!(
                        "refusing to follow a symlink inside a managed directory: {}",
                        current.display()
                    ));
                }
                Ok(metadata) if !metadata.is_dir() => {
                    return Err(format!(
                        "managed path component is not a directory: {}",
                        current.display()
                    ));
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    fs::create_dir(&current).map_err(to_message)?;
                }
                Err(error) => return Err(to_message(error)),
            }
            let canonical_current = fs::canonicalize(&current).map_err(to_message)?;
            if !canonical_current.starts_with(&canonical_root) {
                return Err(format!(
                    "managed path resolves outside its approved root: {}",
                    current.display()
                ));
            }
        }
        Ok(())
    }
}

impl ExecutionEngine for LocalExecutionEngine {
    fn publish_files(&self, execution: &PreparedExecution) -> Result<(), String> {
        // An `UntilExit` copy belongs to a launch. Its destination is checked as
        // for a launch, before anything is written, but the copy is not made.
        for file_copy in &execution.file_copies {
            if file_copy.lifetime == CopyLifetime::UntilExit {
                self.managed_root_for(&file_copy.destination)?;
            }
        }
        self.materialize(execution, false)
    }

    fn execute(&self, execution: &PreparedExecution) -> Result<ExecutionOutcome, String> {
        // One identifier per launch: it names the monitor thread and both logs.
        let launch_id = uuid::Uuid::new_v4();
        // Taken before the files are written, so another launch that ends meanwhile
        // cannot remove a copy this one is about to use.
        let lease = self.lease_temporary_copies(execution)?;
        let (child_sender, child_receiver) =
            std::sync::mpsc::sync_channel::<(std::process::Child, Instant)>(1);
        let launches = Arc::clone(&self.launches);
        let monitor = std::thread::Builder::new()
            .name(format!("basalto-child-{launch_id}"))
            .spawn(move || {
                if let Ok((mut child, started)) = child_receiver.recv() {
                    // Basalto intentionally does not block the IPC call for a game's
                    // lifetime, but the child still has to be waited on after it exits.
                    let status = child.wait().ok();
                    record_exit(&launches, child.id(), process_exit(status, started));
                }
                // Also reached when the launch failed and no child was sent.
                drop(lease);
            })
            .map_err(|error| format!("failed to start process-monitor thread: {error}"))?;
        // Dropping a JoinHandle detaches the monitor; it continues owning and reaping the child.
        drop(monitor);

        let (child, outcome) = self.spawn(launch_id, execution, |_| {})?;
        let started = Instant::now();
        // Recorded before the monitor owns the child, so the exit always comes after.
        lock(&self.launches).insert(outcome.process_id, LaunchStatus::Running);
        child_sender.send((child, started)).map_err(|error| {
            let (mut child, _) = error.0;
            let _ = child.kill();
            let status = child.wait().ok();
            record_exit(&self.launches, child.id(), process_exit(status, started));
            "process monitor stopped before accepting the launched process".to_string()
        })?;
        Ok(outcome)
    }

    fn launch_status(&self, process_id: u32) -> LaunchStatus {
        lock(&self.launches)
            .get(&process_id)
            .cloned()
            .unwrap_or(LaunchStatus::Unknown)
    }
}

impl LocalExecutionEngine {
    /// A supervised test owns/reaps the returned child; ordinary launches transfer
    /// it to their detached monitor. Both use identical materialization/log policy.
    pub(crate) fn spawn_owned(
        &self,
        execution: &PreparedExecution,
        configure: impl FnOnce(&mut Command),
    ) -> Result<(std::process::Child, ExecutionOutcome), String> {
        self.spawn(uuid::Uuid::new_v4(), execution, configure)
    }

    /// Writes the plan's files and starts its program, with the output going
    /// to two new log files named after `launch_id`.
    fn spawn(
        &self,
        launch_id: uuid::Uuid,
        execution: &PreparedExecution,
        configure: impl FnOnce(&mut Command),
    ) -> Result<(std::process::Child, ExecutionOutcome), String> {
        self.materialize(execution, true)?;
        let stdout_log_path = self.log_directory.join(format!("{launch_id}.stdout.log"));
        let stderr_log_path = self.log_directory.join(format!("{launch_id}.stderr.log"));
        self.prepare_destination(&stdout_log_path)?;
        self.prepare_destination(&stderr_log_path)?;
        let stdout_log = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&stdout_log_path)
            .map_err(to_message)?;
        let stderr_log = match OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&stderr_log_path)
        {
            Ok(file) => file,
            Err(error) => {
                let _ = fs::remove_file(&stdout_log_path);
                return Err(to_message(error));
            }
        };
        let mut command = Command::new(&execution.program);
        command
            .args(&execution.arguments)
            .envs(&execution.environment)
            .stdout(Stdio::from(stdout_log))
            .stderr(Stdio::from(stderr_log));
        if let Some(working_directory) = &execution.working_directory {
            command.current_dir(working_directory);
        }
        configure(&mut command);
        match command.spawn() {
            Ok(child) => {
                let process_id = child.id();
                Ok((
                    child,
                    ExecutionOutcome {
                        process_id,
                        stdout_log_path,
                        stderr_log_path,
                    },
                ))
            }
            Err(error) => {
                let _ = fs::remove_file(&stdout_log_path);
                let _ = fs::remove_file(&stderr_log_path);
                Err(to_message(error))
            }
        }
    }
}

/// Copies `source` to a temporary file beside `destination`, syncs it, then
/// renames it into place, so a reader never sees a partial copy. This is not
/// `fs_guard::publish`, which takes the complete bytes: a copied file is
/// streamed, whatever its size, and never held in memory.
fn atomic_copy(source: &Path, destination: &Path) -> Result<(), String> {
    let parent = destination
        .parent()
        .ok_or_else(|| format!("output path {} has no parent", destination.display()))?;
    let temporary = parent.join(format!(".basalto-{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut input = fs::File::open(source).map_err(to_message)?;
        let mut output = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)
            .map_err(to_message)?;
        io::copy(&mut input, &mut output).map_err(to_message)?;
        output.sync_all().map_err(to_message)?;
        fs::rename(&temporary, destination).map_err(to_message)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::{
        domain::{BackendId, FileCopy, GeneratedFile, PreparedExecution},
        test_support::wait_until,
    };
    use std::path::Path;

    /// A plan that starts `program` without arguments and writes no file.
    fn plan(program: &str) -> PreparedExecution {
        PreparedExecution {
            backend_id: BackendId::new("test").unwrap(),
            program: program.into(),
            arguments: vec![],
            working_directory: None,
            environment: BTreeMap::new(),
            generated_files: vec![],
            file_copies: vec![],
        }
    }

    /// A plan that writes `contents` to `path` and starts `/bin/true`.
    fn file_plan(path: impl Into<PathBuf>, contents: &str) -> PreparedExecution {
        PreparedExecution {
            generated_files: vec![GeneratedFile {
                path: path.into(),
                contents: contents.into(),
            }],
            ..plan("/bin/true")
        }
    }

    /// A plan that makes `copies` and starts `program`.
    fn copy_plan(program: &str, copies: Vec<FileCopy>) -> PreparedExecution {
        PreparedExecution {
            file_copies: copies,
            ..plan(program)
        }
    }

    /// A plan that runs `script` in a shell and writes no file.
    fn shell_plan(script: &str) -> PreparedExecution {
        PreparedExecution {
            arguments: vec!["-c".into(), script.into()],
            ..plan("/bin/sh")
        }
    }

    fn engine_in(directory: &Path) -> LocalExecutionEngine {
        LocalExecutionEngine::new(vec![directory.join("managed")], directory.join("logs"))
    }

    fn wait_for_exit(engine: &LocalExecutionEngine, process_id: u32) -> ProcessExit {
        wait_until("the launched process to end", || {
            matches!(engine.launch_status(process_id), LaunchStatus::Exited(_))
        });
        match engine.launch_status(process_id) {
            LaunchStatus::Exited(exit) => exit,
            other => panic!("expected an exit, got {other:?}"),
        }
    }

    #[test]
    fn writes_inside_allowed_root_and_launches_without_a_shell() {
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("generated/config.txt");
        let engine = LocalExecutionEngine::new(
            vec![directory.path().to_path_buf()],
            directory.path().join("logs"),
        );
        let execution = file_plan(&output, "configuration");

        let outcome = engine.execute(&execution).unwrap();
        assert!(outcome.process_id > 0);
        assert!(outcome.stdout_log_path.is_file());
        assert!(outcome.stderr_log_path.is_file());
        assert_eq!(fs::read_to_string(output).unwrap(), "configuration");
    }

    #[test]
    fn refuses_writes_outside_allowed_roots() {
        let directory = tempfile::tempdir().unwrap();
        let engine = LocalExecutionEngine::new(
            vec![directory.path().join("managed")],
            directory.path().join("logs"),
        );
        let execution = file_plan(directory.path().join("outside/config.txt"), "configuration");

        assert!(engine.execute(&execution).unwrap_err().contains("refusing"));
    }

    #[test]
    fn refuses_relative_output_even_with_a_relative_allowed_root() {
        let engine =
            LocalExecutionEngine::new(vec![PathBuf::from("managed")], PathBuf::from("logs"));
        let execution = file_plan("managed/config.txt", "configuration");

        assert!(engine
            .execute(&execution)
            .unwrap_err()
            .contains("relative managed path"));
    }

    #[test]
    fn refuses_a_symlink_that_escapes_a_managed_root() {
        use std::os::unix::fs::symlink;

        let directory = tempfile::tempdir().unwrap();
        let managed = directory.path().join("managed");
        let outside = directory.path().join("outside");
        fs::create_dir_all(&managed).unwrap();
        fs::create_dir_all(&outside).unwrap();
        symlink(&outside, managed.join("escape")).unwrap();
        let output = managed.join("escape/config.txt");
        let engine = LocalExecutionEngine::new(vec![managed], directory.path().join("logs"));
        let execution = file_plan(output, "configuration");

        assert!(engine.execute(&execution).unwrap_err().contains("symlink"));
        assert!(!outside.join("config.txt").exists());
    }

    #[test]
    fn removes_until_exit_copies_after_the_process_exits_and_keeps_persistent_ones() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("effect.fx");
        fs::write(&source, "effect").unwrap();
        let managed = directory.path().join("managed");
        let engine =
            LocalExecutionEngine::new(vec![managed.clone()], directory.path().join("logs"));
        let temporary = managed.join("shaders/basalto_effect.fx");
        let persistent = managed.join("kept/effect.fx");
        let execution = copy_plan(
            "/bin/true",
            vec![
                FileCopy {
                    source: source.clone(),
                    destination: temporary.clone(),
                    lifetime: CopyLifetime::UntilExit,
                },
                FileCopy {
                    source,
                    destination: persistent.clone(),
                    lifetime: CopyLifetime::Persistent,
                },
            ],
        );

        engine.execute(&execution).unwrap();
        wait_until("the temporary copy to be removed", || !temporary.exists());
        assert!(persistent.is_file());
        assert!(managed.join("shaders").is_dir());
    }

    #[test]
    fn keeps_a_shared_copy_until_the_last_launch_using_it_ends() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().to_path_buf();
        let copy = root.join("basalto_effect.fx");
        fs::write(&copy, "effect").unwrap();
        let counts = TemporaryCopies::default();

        let first = CopyLease::acquire(&counts, vec![(root.clone(), copy.clone())]);
        let second = CopyLease::acquire(&counts, vec![(root, copy.clone())]);
        drop(first);
        assert!(copy.is_file());
        drop(second);
        assert!(!copy.exists());
        assert!(counts.lock().unwrap().is_empty());
    }

    #[test]
    fn removes_the_copy_of_a_launch_that_failed_to_start() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("effect.fx");
        fs::write(&source, "effect").unwrap();
        let managed = directory.path().join("managed");
        let engine =
            LocalExecutionEngine::new(vec![managed.clone()], directory.path().join("logs"));
        let temporary = managed.join("basalto_effect.fx");
        let execution = copy_plan(
            "/nonexistent/basalto-test-program",
            vec![FileCopy {
                source,
                destination: temporary.clone(),
                lifetime: CopyLifetime::UntilExit,
            }],
        );

        assert!(engine.execute(&execution).is_err());
        wait_until("the temporary copy to be removed", || !temporary.exists());
    }

    #[test]
    fn refuses_an_until_exit_copy_outside_managed_roots_and_leaves_that_file() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("effect.fx");
        fs::write(&source, "effect").unwrap();
        let outside = directory.path().join("user-file.fx");
        fs::write(&outside, "user").unwrap();
        let engine = LocalExecutionEngine::new(
            vec![directory.path().join("managed")],
            directory.path().join("logs"),
        );
        let execution = copy_plan(
            "/bin/true",
            vec![FileCopy {
                source,
                destination: outside.clone(),
                lifetime: CopyLifetime::UntilExit,
            }],
        );

        assert!(engine
            .execute(&execution)
            .unwrap_err()
            .contains("outside Basalto-managed directories"));
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(fs::read_to_string(&outside).unwrap(), "user");
    }

    #[test]
    fn publishing_files_leaves_no_until_exit_copy_behind() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("effect.fx");
        fs::write(&source, "effect").unwrap();
        let managed = directory.path().join("managed");
        let engine =
            LocalExecutionEngine::new(vec![managed.clone()], directory.path().join("logs"));
        let temporary = managed.join("shaders/basalto_effect.fx");
        let persistent = managed.join("kept/effect.fx");
        let generated = managed.join("generated/config.txt");
        let execution = PreparedExecution {
            file_copies: vec![
                FileCopy {
                    source: source.clone(),
                    destination: temporary.clone(),
                    lifetime: CopyLifetime::UntilExit,
                },
                FileCopy {
                    source,
                    destination: persistent.clone(),
                    lifetime: CopyLifetime::Persistent,
                },
            ],
            ..file_plan(&generated, "configuration")
        };

        engine.publish_files(&execution).unwrap();

        // No process is started, so nothing would remove the copy later.
        assert!(!temporary.exists());
        assert!(!managed.join("shaders").exists());
        assert!(persistent.is_file());
        assert_eq!(fs::read_to_string(generated).unwrap(), "configuration");
    }

    #[test]
    fn a_generated_file_replaces_the_one_from_an_earlier_plan_and_leaves_nothing_beside_it() {
        let directory = tempfile::tempdir().unwrap();
        let managed = directory.path().join("managed");
        let engine =
            LocalExecutionEngine::new(vec![managed.clone()], directory.path().join("logs"));
        let generated = managed.join("config.txt");
        for contents in ["first", "second"] {
            engine
                .publish_files(&file_plan(&generated, contents))
                .unwrap();
            assert_eq!(fs::read_to_string(&generated).unwrap(), contents);
        }
        assert_eq!(fs::read_dir(&managed).unwrap().count(), 1);
    }

    #[test]
    fn publishing_files_refuses_an_until_exit_destination_outside_managed_roots_before_writing() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("effect.fx");
        fs::write(&source, "effect").unwrap();
        let managed = directory.path().join("managed");
        let engine =
            LocalExecutionEngine::new(vec![managed.clone()], directory.path().join("logs"));
        let outside = directory.path().join("user-file.fx");
        let generated = managed.join("config.txt");
        let execution = PreparedExecution {
            file_copies: vec![FileCopy {
                source,
                destination: outside.clone(),
                lifetime: CopyLifetime::UntilExit,
            }],
            ..file_plan(&generated, "configuration")
        };

        assert!(engine
            .publish_files(&execution)
            .unwrap_err()
            .contains("outside Basalto-managed directories"));
        assert!(!outside.exists());
        assert!(!generated.exists());
    }

    #[test]
    fn reports_the_exit_code_of_a_process_that_ends_right_away() {
        let directory = tempfile::tempdir().unwrap();
        let engine = engine_in(directory.path());

        let outcome = engine.execute(&shell_plan("exit 3")).unwrap();
        let exit = wait_for_exit(&engine, outcome.process_id);

        assert_eq!(exit.code, Some(3));
        assert_eq!(exit.signal, None);
        assert!(exit.elapsed_ms < 10_000);
    }

    #[test]
    fn reports_running_until_the_process_ends() {
        let directory = tempfile::tempdir().unwrap();
        let engine = engine_in(directory.path());

        let outcome = engine.execute(&shell_plan("sleep 0.5")).unwrap();
        assert_eq!(
            engine.launch_status(outcome.process_id),
            LaunchStatus::Running
        );
        let exit = wait_for_exit(&engine, outcome.process_id);

        assert_eq!(exit.code, Some(0));
        assert!(exit.elapsed_ms >= 400);
    }

    #[test]
    fn reports_the_signal_that_ended_a_process() {
        let directory = tempfile::tempdir().unwrap();
        let engine = engine_in(directory.path());

        let outcome = engine.execute(&shell_plan("kill -9 $$")).unwrap();
        let exit = wait_for_exit(&engine, outcome.process_id);

        assert_eq!(exit.code, None);
        assert_eq!(exit.signal, Some(9));
    }

    #[test]
    fn a_process_it_did_not_start_is_unknown() {
        let directory = tempfile::tempdir().unwrap();
        assert_eq!(
            engine_in(directory.path()).launch_status(1),
            LaunchStatus::Unknown
        );
    }

    #[test]
    fn keeps_a_bounded_number_of_ended_launches() {
        let launches = Launches::default();
        let exit = ProcessExit {
            elapsed_ms: 1,
            code: Some(0),
            signal: None,
        };
        launches
            .lock()
            .unwrap()
            .insert(999_999, LaunchStatus::Running);
        for id in 1..=(KEPT_EXITED_LAUNCHES as u32 + 10) {
            record_exit(&launches, id, exit.clone());
        }

        let launches = launches.lock().unwrap();
        assert!(launches.len() <= KEPT_EXITED_LAUNCHES);
        assert_eq!(launches.get(&999_999), Some(&LaunchStatus::Running));
        assert!(launches.contains_key(&(KEPT_EXITED_LAUNCHES as u32 + 10)));
    }

    #[test]
    fn does_not_remove_a_symlink_left_at_a_copy_destination() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("managed");
        fs::create_dir_all(&root).unwrap();
        let target = directory.path().join("user-file.fx");
        fs::write(&target, "user").unwrap();
        let link = root.join("basalto_effect.fx");
        std::os::unix::fs::symlink(&target, &link).unwrap();

        drop(CopyLease::acquire(
            &TemporaryCopies::default(),
            vec![(root, link.clone())],
        ));
        assert!(fs::symlink_metadata(&link).is_ok());
        assert_eq!(fs::read_to_string(&target).unwrap(), "user");
    }
}
