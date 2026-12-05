use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{BackendId, CompatibilityIssue, Game, Preset, Shader, ShaderFormat};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendDescriptor {
    pub id: BackendId,
    pub name: String,
    pub role: BackendRole,
    pub capabilities: BackendCapabilities,
    pub availability: BackendAvailability,
    pub detected_path: Option<PathBuf>,
    /// Whether saved changes reach a game that is already running.
    pub live_updates: bool,
    /// The overlay the backend shows inside a running game, when it has one.
    pub in_game_overlay: Option<InGameOverlay>,
    /// Whether Basalto includes a build of this backend: one it installs into
    /// its own data folder and can enable or disable. It says the build exists,
    /// not that it is enabled.
    pub managed_build: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BackendRole {
    Primary,
    Experimental,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendCapabilities {
    pub shader_formats: Vec<ShaderFormat>,
    pub max_effects: Option<usize>,
    pub external_textures: bool,
    pub depth_buffer: bool,
    pub runtime_parameters: bool,
    /// Reviewed scalar settings on next launch, distinct from live controls.
    #[serde(default)]
    pub curated_parameters: bool,
    pub effect_ordering: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum BackendAvailability {
    Available,
    Unavailable { reason: String },
}

impl BackendAvailability {
    pub fn is_available(&self) -> bool {
        matches!(self, Self::Available)
    }
}

#[derive(Debug, Clone, Default)]
pub struct SystemContext {
    pub executable_search_paths: Vec<PathBuf>,
    pub implicit_layer_override_directories: Option<Vec<PathBuf>>,
    pub additional_implicit_layer_directories: Vec<PathBuf>,
    /// Paths the existence checks below accept without asking the filesystem.
    /// Only tests fill this list: it lets a test say "this file exists" without
    /// creating it. The running application always leaves it empty, so every
    /// check there is answered by the filesystem.
    pub existing_paths: Vec<PathBuf>,
    pub application_data_directory: PathBuf,
    pub user_config_directory: PathBuf,
    pub user_data_directory: PathBuf,
    pub system_config_directories: Vec<PathBuf>,
    pub system_data_directories: Vec<PathBuf>,
    pub home_directory: Option<PathBuf>,
}

impl SystemContext {
    pub fn find_executable(&self, name: &str) -> Option<PathBuf> {
        self.executable_search_paths
            .iter()
            .map(|path| path.join(name))
            .find(|candidate| self.is_declared_existing(candidate) || is_executable_file(candidate))
    }

    pub fn file_exists(&self, path: &Path) -> bool {
        self.is_declared_existing(path) || path.is_file()
    }

    pub fn directory_exists(&self, path: &Path) -> bool {
        self.is_declared_existing(path) || path.is_dir()
    }

    pub fn command_exists(&self, program: &Path) -> bool {
        if program.components().count() == 1 {
            program
                .to_str()
                .and_then(|name| self.find_executable(name))
                .is_some()
        } else {
            self.file_exists(program)
        }
    }

    /// Whether a test declared that `path` exists (see `existing_paths`).
    fn is_declared_existing(&self, path: &Path) -> bool {
        self.existing_paths.iter().any(|existing| existing == path)
    }
}

fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedExecution {
    pub backend_id: BackendId,
    pub program: PathBuf,
    pub arguments: Vec<String>,
    pub working_directory: Option<PathBuf>,
    pub environment: BTreeMap<String, String>,
    pub generated_files: Vec<GeneratedFile>,
    pub file_copies: Vec<FileCopy>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionOutcome {
    pub process_id: u32,
    pub stdout_log_path: PathBuf,
    pub stderr_log_path: PathBuf,
}

/// What the execution engine knows about a process it started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum LaunchStatus {
    Running,
    Exited(ProcessExit),
    /// Not started by this engine, for example before Basalto was restarted.
    Unknown,
}

/// How a launched process ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessExit {
    /// Time from the start to the exit, in milliseconds.
    pub elapsed_ms: u64,
    /// Exit code, when the process exited by itself.
    pub code: Option<i32>,
    /// Signal number, when a signal ended the process.
    pub signal: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedFile {
    pub path: PathBuf,
    pub contents: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileCopy {
    pub source: PathBuf,
    pub destination: PathBuf,
    #[serde(default)]
    pub lifetime: CopyLifetime,
}

/// How long a copied file must exist. The backend declares it in the plan; the
/// execution engine enforces it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CopyLifetime {
    /// Stays after the launched process exits.
    #[default]
    Persistent,
    /// Removed after the launched process exits, once no other process launched
    /// in the same Basalto session uses the same destination. If Basalto exits
    /// before the process, the copy stays until a later launch that uses it ends.
    UntilExit,
}

/// What one inspection of the system found about a backend. A descriptor copies
/// the five answers; resolution reads the availability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendDetection {
    pub availability: BackendAvailability,
    /// The program or file the backend was found at, when it has one.
    pub detected_path: Option<PathBuf>,
    /// Whether rewriting this backend's generated files changes a game that is
    /// already running (otherwise changes apply on the next launch).
    pub live_updates: bool,
    /// The overlay the backend shows inside a running game, when it has one.
    pub in_game_overlay: Option<InGameOverlay>,
    /// Whether Basalto includes a build of this backend: one it installs into
    /// its own data folder and can enable or disable. It says the build exists,
    /// not that it is enabled; `availability` and `detected_path` say what is
    /// in use.
    pub managed_build: bool,
}

impl BackendDetection {
    /// Usable here; nothing else found. Enough for a mechanism with no program
    /// or file to locate, no live updates, no overlay and no build included
    /// in Basalto.
    pub fn available() -> Self {
        Self {
            availability: BackendAvailability::Available,
            detected_path: None,
            live_updates: false,
            in_game_overlay: None,
            managed_build: false,
        }
    }

    /// Not usable here, with the reason shown to the user.
    pub fn unavailable(reason: impl Into<String>) -> Self {
        Self {
            availability: BackendAvailability::Unavailable {
                reason: reason.into(),
            },
            ..Self::available()
        }
    }

    /// The same detection with the program or file the backend was found at.
    pub fn with_detected_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.detected_path = Some(path.into());
        self
    }
}

/// An overlay a backend shows inside a running game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InGameOverlay {
    /// The key that opens and closes it, as the backend's configuration names it.
    pub toggle_key: String,
}

/// Candidates a running game may switch to or try, for backends with an in-game
/// overlay; the backend offers those it can run.
#[derive(Debug, Clone, Default)]
pub struct InGameMenu<'a> {
    /// Presets in catalog order; the preset being applied appears as applied (an
    /// unsaved edit included).
    pub presets: Vec<&'a Preset>,
    /// Effects the user has not hidden, in display order.
    pub library: Vec<&'a Shader>,
}

/// One mechanism that applies post-processing to a game.
///
/// An adapter must implement six methods: `id`, `name`, `role`,
/// `capabilities`, `detection` and `prepare`. The others have defaults that
/// suit a mechanism with no rule of its own, no generated files and nothing to
/// offer inside a running game.
pub trait PostProcessingBackend: Send + Sync {
    fn id(&self) -> BackendId;
    fn name(&self) -> &'static str;
    fn role(&self) -> BackendRole;
    /// What this backend declares it can do. The application checks every preset
    /// against this declaration, for every backend (see `compatibility`), so it
    /// must describe the mechanism accurately.
    fn capabilities(&self) -> BackendCapabilities;
    /// The one inspection of the system: whether the backend can be used here,
    /// where it was found, whether it updates a running game, whether it has
    /// an in-game overlay and whether Basalto includes a build of it. Never
    /// writes. A caller that needs several of these answers asks once and reads
    /// them from the result.
    fn detection(&self, context: &SystemContext) -> BackendDetection;
    /// The plan for starting `game` with `preset`: the program, its arguments and
    /// environment, and the files to write. It writes none of them; the
    /// execution engine does, inside `managed_output_roots`.
    ///
    /// The application calls this after its evaluation of the same game, preset
    /// and shaders (declared capabilities, `compatibility`, existing paths)
    /// found no blocking issue. Warnings may remain, and the user may not have
    /// accepted them yet: the plan is shown before a launch is confirmed. One
    /// exception: when only the files are rewritten, for a game that is running
    /// or idle, `preset` may have no enabled effect, which turns the effects
    /// off. `preset` is not always stored in the catalog: it may be an unsaved
    /// edit, or the empty preset of a game that has none assigned.
    ///
    /// The system can change between the evaluation and this call, so an
    /// implementation still returns `Err` with the reason when something it
    /// needs is missing.
    fn prepare(
        &self,
        context: &SystemContext,
        game: &Game,
        preset: &Preset,
        shaders: &[Shader],
    ) -> Result<PreparedExecution, String>;

    // The methods below are optional: each has a default.

    /// The issues specific to this backend's mechanism when `preset` is applied
    /// to `game` in this environment: its configuration limits, the game's
    /// execution context and any setup state of its own. Never writes.
    ///
    /// Not to be repeated here: the application checks the declared
    /// `capabilities` (formats, effect count, textures, depth, parameters,
    /// ordering) for every backend, and that the game's program and the shaders'
    /// files exist. It reports the capability issues first, then the ones
    /// returned here, then the missing paths, and derives the compatibility
    /// level from all of them.
    ///
    /// Default: no issue, for a mechanism with no rule beyond its declared
    /// capabilities.
    fn compatibility(
        &self,
        _context: &SystemContext,
        _game: &Game,
        _preset: &Preset,
        _shaders: &[Shader],
    ) -> Vec<CompatibilityIssue> {
        Vec::new()
    }
    /// The directories under which the files of this backend's plans are
    /// written (`generated_files` and the destinations of `file_copies`). The
    /// execution engine refuses to write a plan's file outside the directories
    /// the registered backends declare here.
    ///
    /// Default: no directory, for a mechanism whose plans write no files.
    fn managed_output_roots(&self, _context: &SystemContext) -> Vec<PathBuf> {
        Vec::new()
    }
    /// Adds `menu` to a prepared execution so the running game can offer it.
    /// `applied` is the preset `execution` was prepared for. Default: nothing.
    fn offer_in_game(
        &self,
        _context: &SystemContext,
        _game: &Game,
        _applied: &Preset,
        _execution: &mut PreparedExecution,
        _menu: &InGameMenu<'_>,
        _shaders: &[Shader],
    ) -> Result<(), String> {
        Ok(())
    }
    /// The preset the game uses after changes made in it (for example in an
    /// in-game overlay) since its configuration was written: `current` changed, one
    /// of `presets` the game switched to (possibly changed), or a new preset (new
    /// id). `None` when nothing changed, which is also the default.
    fn in_game_changes(
        &self,
        _context: &SystemContext,
        _game: &Game,
        _current: Option<&Preset>,
        _presets: &[Preset],
        _shaders: &[Shader],
    ) -> Result<Option<Preset>, String> {
        Ok(None)
    }
    /// Forgets the changes `in_game_changes` reports. Default: nothing to forget.
    fn clear_in_game_changes(&self, _context: &SystemContext, _game: &Game) -> Result<(), String> {
        Ok(())
    }
}
