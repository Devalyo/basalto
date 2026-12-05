# Architecture

How Basalto's code is organized and why. Per-backend behavior is in
[docs/BACKENDS.md](docs/BACKENDS.md); setup and commands in
[docs/RUNNING.md](docs/RUNNING.md).

## 1. Goals

Basalto must support several post-processing mechanisms without coupling the
rest of the application to any one of them:

- backend interchangeability;
- separation of UI and system integration;
- testable application logic;
- explicit compatibility handling;
- incremental backend implementation.

## 2. Layers

```text
React / TypeScript UI (src/)
        |  Tauri IPC: typed requests, JSON responses
        v
Desktop shell (src-tauri/)        composition root + thin commands
        |
        v
Application services              basalto-core::application
        |  depend on domain types and on ports (traits)
        v
Ports ───────────────────────────► implemented by
  application::ports                infrastructure (files, processes, payloads)
  domain::PostProcessingBackend     backends (vkBasalt, Gamescope)
```

The core (`crates/basalto-core`) has one module per layer, and their imports
follow one rule (a fifth module, `error`, holds the error type the services
return):

- `domain` imports none of the other three;
- `application` imports `domain` and defines the ports;
- `infrastructure` imports `domain` and implements the ports of `application`;
- `backends` imports `domain` and implements `PostProcessingBackend`.

Outside tests, no code in `application` or `infrastructure` imports `backends`.
`src-tauri/src/lib.rs` is the composition root: it builds the concrete objects
once at start-up and hands them to the services. The core has no Tauri or GUI
dependency, so it compiles and is tested without a desktop.

### Exceptions to the rule

The complete list of imports that break the rule. Each is a direct import of
`infrastructure` from code that, by the rule, should reach it through a port.
(File access that needs no import, such as the vkBasalt adapter's own reads
through `std::fs`, is listed in section 5.)

From `application`:

| Imported | Where | Why |
|---|---|---|
| `starter_pack()` | `starter_content_service.rs`, `preview_service.rs`, `in_game_changes.rs` | The manifest of the included collection is compiled into the binary and parsed once. The services read it to make a preset from an included template and to name a control in a change summary. |
| `is_starter_shader()` | `catalog_service.rs` | Refuses to edit or delete the registration of an included effect. |
| `verified_starter_effect()` | `compatibility.rs` | An included effect's reviewed controls and reference runs are trusted only while its file on disk is byte-identical to the embedded one. This call reads that file. |
| `ManagedVkBasaltStore` | `managed_backend_service.rs` | `ManagedBackendService` holds the concrete store of the included vkBasalt build; there is no port for "a backend's included build". |

From `backends`, in the vkBasalt adapter only (the Gamescope adapter imports
nothing from `infrastructure`):

| Imported | Where | Why |
|---|---|---|
| `active_managed_vkbasalt()` | `vkbasalt/detection.rs`, `vkbasalt/mod.rs` | Whether the included build is the vkBasalt in use, with its installed files verified. |
| `LinuxDependencyProbe` (and its trait `RuntimeDependencyProbe`) | `vkbasalt/mod.rs` | `prepare` asks the host's dynamic loader whether the included library still loads. |
| `verified_starter_effect()` | `vkbasalt/config.rs`, `vkbasalt/overlay.rs` | The reviewed controls of an included effect are written into the configuration only while its file is the included one. |
| `starter_pack()` | `vkbasalt/overlay.rs` | The reviewed controls again, to take back the values changed in the overlay. |
| `fs_guard::read_regular_bounded` (and its error type) | `vkbasalt/overlay.rs` | The overlay's state file is written by the game's process, so it is read with the shared bounded, no-follow reader. |

The included-content functions return data compiled into this application;
they are not interchangeable services. The store, and the adapter's use of it,
is a shortcut around the port rule that exists because one backend has an
included build. The application-side exceptions are technical debt.

Two more that are not Rust imports:

- **The interface reads the core's manifest file.**
  `src/features/library/starterContent.ts` imports
  `crates/basalto-core/assets/starter/v3/manifest.json` at build time for the
  names, descriptions, hashes and control ranges of the included effects and
  templates, instead of receiving them over IPC. Both sides are built from the
  same file, so they cannot disagree within one build.
- **`SystemContext`, a domain type, asks the file system.** Its `file_exists`,
  `directory_exists`, `find_executable` and `command_exists` call the standard
  library's file checks directly. `existing_paths` is the seam: a path listed
  there counts as existing without a check. Only tests fill it;
  `infrastructure::detect_system_context` always leaves it empty.

### Properties of the whole core

- **No `unsafe` code.** Both crates declare `#![forbid(unsafe_code)]`
  (`crates/basalto-core/src/lib.rs`, `src-tauri/src/lib.rs` and `main.rs`), so
  the compiler rejects any.
- **Linux only.** The core uses `std::os::unix` without conditional
  compilation, and the binaries it includes (the vkBasalt build and the preview
  tools) run on Linux x86-64 with glibc; `infrastructure::bundled_payloads_supported`
  is the one check for that. The crate documentation in `lib.rs` states the
  supported target.
- **Errors are text below the service boundary.** The fallible backend methods
  and the ports return `Result<_, String>`; `CatalogRepository` is the
  exception and returns `AppError`. A service turns each text into the
  `AppError` variant of the call that failed (`Backend`, `Execution`,
  `Persistence`, …), and a command turns `AppError` into
  `AppErrorDto { code, message }`. Typed errors per port are not implemented:
  the code says which operation failed, not which condition caused it.

## 3. Repository layout

```text
Cargo.toml                 workspace: crates/basalto-core + src-tauri (one Cargo.lock, one target/)
crates/basalto-core/
  src/
    lib.rs                 crate documentation, #![forbid(unsafe_code)]
    error.rs               AppError and its IPC form, AppErrorDto
    domain/                Game, Shader, Preset, Catalog, ids, compatibility types, the backend
                           contract (backend.rs), included-content, managed-build and preview types
    application/
      ports.rs             CatalogRepository, ShaderLibrary, ExecutionEngine, StarterLibrary,
                           PreviewRuntime
      backend_registry.rs  descriptors and backend resolution
      compatibility.rs     the one compatibility evaluation
      catalog_service.rs   games, shaders, presets
      post_processing_service.rs   PostProcessingService: evaluate / prepare / apply
      live_update.rs               the same service: live updates
      in_game_changes.rs           the same service: changes made in a running game
      managed_backend_service.rs   included vkBasalt build
      preview_service.rs   preview sessions
      starter_content_service.rs   included effects and preset copies
      lifecycle.rs         ApplicationLifecycle: one operation at a time
    backends/
      mod.rs               built_in_backends(), native_preview_backend()
      gamescope.rs         the Gamescope adapter
      vkbasalt/            the vkBasalt adapter: mod.rs (the contract), detection.rs, target.rs,
                           config.rs, overlay.rs
      support.rs           helpers both adapters use
    infrastructure/
      fs_guard.rs          no-follow file checks, bounded reads, atomic publish
      process_guard.rs     owned child processes: bounded waits, kill or graceful stop
      loader_probe.rs      dynamic-loader check of an included binary
      json_catalog_repository.rs, shader_library.rs, execution.rs, system_context.rs
      managed_vkbasalt.rs, starter_library.rs, bundled_vkmark.rs    embedded payloads
      vkmark_files.rs      generated file table of the vkmark payload (included by bundled_vkmark.rs)
      preview_runtime.rs   preview: captured frames on private displays
      preview_window.rs    preview: the native comparison window
      preview_scene.rs     preview: the scene process both presentations start and supervise
    test_support.rs        test builders (compiled only for tests)
  tests/backend_extension.rs   a third backend written against the public interface (section 9)
  examples/                opt-in native harnesses (docs/RUNNING.md)
  assets/                  the embedded payloads: starter/, backends/vkbasalt/, preview/vkmark/
src-tauri/src/             lib.rs (composition root), commands/mod.rs (IPC adapters)
src/                       React UI (section 15)
scripts/                   start, build, validation and harness wrappers
third-party/               build recipes and patches for the bundled vkBasalt and vkmark
fixtures/shaders/          the controlled test effect
docs/                      user and developer documentation
```

## 4. Domain model

- **Game**: name, launch target (program, arguments, working directory), execution
  environment (native, compatibility layer with runtime/prefix, or unknown),
  graphics API, backend preference (`Automatic` or `Specific(BackendId)`) and the
  assigned preset.
- **Shader**: name, managed source path, format (ReShade FX, GLSL fragment, LUT
  .cube/.png), include and texture paths, declared requirements (external
  textures, depth buffer, runtime parameters).
- **Preset**: ordered effects, each referencing a shader (at most once per
  preset), enabled or disabled, with parameter values by name.
- **Catalog**: the aggregate of games, shaders, presets and the list of hidden
  shaders, with a schema version. It validates identifiers and
  cross-references, so no game points at a missing preset and no preset at a
  missing shader.

Identifiers are typed newtypes. `BackendId` validates on deserialization, so an
invalid identifier cannot enter the catalog.

Three places where the model is wider than what the backends apply:

- A GLSL fragment shader can be imported, but neither registered backend
  declares that format, so a preset that enables one is `Unsupported`.
- A preset can store a number, a boolean or a text under any parameter name.
  Only numbers of the reviewed controls of included effects are applied, and
  only through a backend that declares reviewed parameters; any other override
  is a blocking issue (section 6).
- A game can be marked as running through a compatibility layer, but Basalto
  sets none up: the command runs as registered.

## 5. Backend contract

```rust
pub trait PostProcessingBackend: Send + Sync {
    // Required.
    fn id(&self) -> BackendId;
    fn name(&self) -> &'static str;
    fn role(&self) -> BackendRole;                    // Primary | Experimental
    fn capabilities(&self) -> BackendCapabilities;    // declared; the application enforces it
    fn detection(&self, context: &SystemContext) -> BackendDetection;   // never writes
    fn prepare(&self, context: &SystemContext, game: &Game, preset: &Preset,
               shaders: &[Shader]) -> Result<PreparedExecution, String>;

    // Optional: each has a default.
    fn compatibility(&self, _context: &SystemContext, _game: &Game, _preset: &Preset,
                     _shaders: &[Shader]) -> Vec<CompatibilityIssue> { Vec::new() }
    fn managed_output_roots(&self, _context: &SystemContext) -> Vec<PathBuf> { Vec::new() }
    fn offer_in_game(&self, _context: &SystemContext, _game: &Game, _applied: &Preset,
                     _execution: &mut PreparedExecution, _menu: &InGameMenu<'_>,
                     _shaders: &[Shader]) -> Result<(), String> { Ok(()) }
    fn in_game_changes(&self, _context: &SystemContext, _game: &Game,
                       _current: Option<&Preset>, _presets: &[Preset],
                       _shaders: &[Shader]) -> Result<Option<Preset>, String> { Ok(None) }
    fn clear_in_game_changes(&self, _context: &SystemContext, _game: &Game)
                             -> Result<(), String> { Ok(()) }
}
```

The trait is in `domain/backend.rs`. An adapter must write six methods; the
defaults suit a mechanism with no rule of its own, no generated files and
nothing to offer inside a running game.

**`capabilities`** (`BackendCapabilities`): supported shader formats, maximum
effect count, external textures, depth buffer, runtime parameters, reviewed
(curated) parameters of included effects, effect ordering. It is a declaration:
the application checks every preset against it (section 6).

**`detection`** is the one inspection of the system:

```rust
pub struct BackendDetection {
    pub availability: BackendAvailability,       // Available | Unavailable { reason }
    pub detected_path: Option<PathBuf>,          // where it was found, when it has a location
    pub live_updates: bool,                      // rewritten files change a running game
    pub in_game_overlay: Option<InGameOverlay>,  // { toggle_key }
    pub managed_build: bool,                     // Basalto includes a build of this backend
}
```

A listing or a resolution asks each backend once and reads all five answers
from the result. `BackendRegistry::descriptors` copies them, with id, name,
role and capabilities, into the `BackendDescriptor` the interface receives
(`liveUpdates`, `inGameOverlay { toggleKey }`, `managedBuild`).

**`prepare`** returns a `PreparedExecution`: program, arguments, working
directory, environment, generated files, and file copies with their lifetime.
It writes none of them. What it may assume:

- the application has evaluated the same game, preset and shaders (section 6)
  and found no blocking issue. Warnings may remain, and the user may not have
  accepted them yet;
- one exception: when only the files are rewritten (section 8), the preset may
  have no enabled effect;
- the preset need not be stored in the catalog: it can be an unsaved edit, or
  the empty preset of a game that has none.

The system can change between the evaluation and the call, so `prepare` still
returns `Err` with the reason when something it needs is missing.

**`compatibility`** returns only the issues of the backend's own mechanism.
**`managed_output_roots`** names the directories its plans write under; the
execution engine accepts the union of all registered backends' roots plus its
log directory and refuses any other destination. The three in-game methods are
described in section 8.

A backend never launches the game or writes the files of its plan. The
vkBasalt adapter still touches the system itself:

- `detection`, `compatibility`, `prepare` and `offer_in_game` each ask again
  whether the included build is in use, which re-reads its installed files
  when it is. One launch check therefore verifies them several times;
- with the included build in use, `compatibility` and `prepare` read the first
  bytes of the game's program to tell a 64-bit ELF program from a script, and
  `prepare` runs the dynamic loader on the included library;
- `compatibility`, `prepare` and `offer_in_game` read each enabled ReShade FX
  source to count its techniques;
- `in_game_changes` reads the overlay's state file, and
  `clear_in_game_changes` deletes it. That is the only file an adapter removes
  or writes itself.

Registered backends: `vkbasalt` (native Vulkan layer; ReShade FX and LUT
files, ordered effects, reviewed parameters) and `gamescope` (compositor
wrapper; one ReShade FX effect, no parameters). Both have the role `Primary`.
`backends::built_in_backends()` lists them.

## 6. Compatibility

```rust
pub struct CompatibilityResult {
    pub level: CompatibilityLevel,          // Supported | Partial | Unsupported
    pub issues: Vec<CompatibilityIssue>,    // code, severity (Warning | Error), message
    pub rendering_evidence: Vec<ShaderRenderingEvidence>,
}
```

One evaluation serves every backend, in `application/compatibility.rs`, in a
fixed order:

1. **the preset against the backend's declared capabilities**: no enabled
   effect, too many effects, order not guaranteed (a warning), a shader missing
   from the catalog, format, external textures, depth buffer, parameters, an
   included effect whose file was changed, and an override that is not a
   reviewed control within its range;
2. **the backend's own issues**, from `PostProcessingBackend::compatibility`.
   One rule is shared by both adapters (`backends/support.rs`): a launch target
   that only asks an already-running launcher to start the game
   (`steam -applaunch`, native or Flatpak) is blocked, because the game would
   start outside the process Basalto launches;
3. **the files the launch needs**: the game's program and working directory,
   and each enabled shader's source, include and texture directories;
4. **the reference runs** (`rendering_evidence`): for each enabled effect, the
   reference runs of that effect through this backend
   ([docs/COMMON_EFFECTS.md](docs/COMMON_EFFECTS.md#native-qualification)).
   Only included effects have any.

Steps 1, 3 and 4 are the same code for all backends, so a limit an adapter
declares is enforced even if the adapter never looks at it. The level is
derived from the issues: any error makes the result `Unsupported`, warnings
alone make it `Partial`. Issue codes are explicit (`ShaderFormatUnsupported`,
`EffectCountUnsupported`, `ExecutionEnvironmentUnsupported`, …), so the
interface can say why a preset cannot be applied.

The reference runs are informational and never change the level.
Compatibility checks declared requirements and the game's execution context,
not successful rendering.

## 7. Resolution, preparation and launch

`BackendRegistry` (`application/backend_registry.rs`) keeps the registered
backends and resolves one for a game and preset:

- `Specific(id)`: the backend must exist, be available and have no blocking
  issue. A stored id that no registered backend has (for example one saved by
  an older version) is reported as `BackendNotFound`; the catalog still loads
  and the user can choose another backend.
- `Automatic`: among available backends without a blocking issue, the one with
  the best level (`Supported` over `Partial`); on a tie, the one registered
  first. With none, the result is `NoCompatibleBackend`.

Resolution never branches on a concrete backend: it reads the detection and
the evaluation of section 6.

`PostProcessingService` (`application/post_processing_service.rs`) has three
steps, each under the lifecycle guard (section 13):

1. **evaluate**: compatibility of one game and preset through one named
   backend, available or not;
2. **prepare**: resolve with the game's stored preference (or the one in the
   request), call the backend's `prepare` and `offer_in_game`, and return the
   compatibility result and the plan for inspection. Nothing is written;
3. **apply**: plan again with the same code as step 2, then
   - refuse a `Partial` result unless the request accepts it;
   - refuse when the game holds unsaved changes made in it (section 8);
   - hand the plan to the `ExecutionEngine`.

`LocalExecutionEngine` (`infrastructure/execution.rs`) writes only inside the
declared roots, refusing a symbolic link in the directories below a root, and
each file through a temporary file renamed into place. It starts the program
without a shell, with its output in two new log files. A copy the plan marks
`UntilExit` is removed after the process exits, once no other running launch
uses it; Gamescope's effect copy uses this. The engine records how each
launched process ended (elapsed time, exit code or signal). `launch_status`
reads that without taking the lifecycle guard, so the Launch panel can report
a game that exits right after starting.

## 8. Live updates and in-game changes

Both belong to `PostProcessingService` and are written as further `impl`
blocks in their own files.

**Live updates** (`application/live_update.rs`). A changed preset or
assignment is sent to the games that use it by rewriting their generated
files; no process is started. Three operations:

- `apply_live(preset)`: after a preset was saved, for every game it is
  assigned to;
- `apply_preset_draft_live(draft)`: an unsaved edit of a saved preset,
  validated and never stored;
- `apply_game_live(game)`: after a game's assignment changed; no preset turns
  the effects off.

For each game the service resolves the backend as for a launch, except that a
preset with no enabled effect is accepted, and reads `live_updates` from that
resolution's detection:

- **true:** plan, `offer_in_game`, then `ExecutionEngine::publish_files`, then
  `clear_in_game_changes`. The game's name goes into `games`;
- **false:** an unsaved edit is not written at all. A saved change is written
  for the next launch, unless the game holds unsaved in-game changes, which is
  reported in `skipped`.

`LiveUpdateResult { games, skipped }` carries the outcome per game. A failure
for one game is listed in `skipped` with its reason and the other games are
still updated. A game for which automatic selection finds no backend has no
files to rewrite and is not reported. The call as a whole fails only before
any game is touched: a busy lifecycle, an unreadable catalog, a missing preset
or game, a draft that is invalid or names an unknown shader, or, in
`apply_game_live`, an assigned preset that is missing.

The core keeps no record of which games are running. `games` names every game
whose files were rewritten through a backend that reports live updates; the
interface words it "Live for … if running".

`publish_files` writes a plan's generated files and persistent copies. It
checks the destination of an `UntilExit` copy but does not write the copy,
because no launch would own it and remove it. A Gamescope plan has no
generated file and its only copy is `UntilExit`, so a save or a live update
writes nothing for a game that uses Gamescope.

**In-game changes** (`application/in_game_changes.rs`). A backend with an
in-game overlay can let the user change effects inside the game. Three
optional contract methods carry this: `offer_in_game` adds to a plan the
presets and library effects the game may switch to or try (the service builds
that menu at launch and on every live update), `in_game_changes` returns the
preset the game shows now when it differs from the one applied, and
`clear_in_game_changes` forgets it.

The service's `in_game_changes(game)` returns that preset with one summary
line per change, ready to save through the normal catalog validation;
`discard_in_game_changes(game)` forgets it. A launch is refused while such
changes are neither saved nor discarded.

Only the vkBasalt adapter implements the three methods. It adds the menu only
while the included build, which has the overlay, is in use. It reads the
overlay's state file only if it is a regular file of at most 64 KiB; a
symbolic link or special file at that path is refused.

## 9. Adding a backend

What one writes: a type that implements the six required methods of
section 5. Where one registers it: `backends::built_in_backends()`
(`backends/mod.rs`).

What the shared flow then does without being asked:

- **lists it**: `descriptors` puts it on the Backends screen and in each
  game's backend menu;
- **enforces its declared capabilities**: step 1 of section 6;
- **resolves it**: by name, or automatically by level and then registration
  order;
- **executes its plan**: the engine writes its files under the roots it
  declares and starts its program;
- **stores the preference**: a game's `Specific(BackendId)` is saved in the
  catalog in the same form as for a built-in backend.

The worked example is `crates/basalto-core/tests/backend_extension.rs`: a
third adapter for a fictitious mechanism, written in an integration test and
therefore against the public interface only, registered after the two
built-in ones and used through the unchanged services, engine and catalog.

What a new backend does not get, and how the three features that only vkBasalt
has are expressed without the application naming vkBasalt:

- **Live updates and the in-game overlay** are facts of a backend's detection
  (`live_updates`, `in_game_overlay`) plus the optional methods of section 8.
  A backend that reports neither gets its files written on save and applied on
  the next launch.
- **The included build** is `managed_build` in the detection plus
  `ManagedBackendService`. The flag tells the interface in which backend's
  card to draw the panel. The service holds the concrete vkBasalt store
  (section 2), and its commands take no backend id, so a second backend with
  an included build needs changes there.
- **The preview bench** works with one backend. `backends::native_preview_backend()`
  chooses it, and the composition root passes that id to `PreviewService` and
  to `NativePreviewRuntime`, which refuses a plan made by any other backend.
  The bench sets vkBasalt's environment variables and reads vkBasalt's log
  lines; supporting another backend means extending the bench.
- **Reference runs** of the included effects are listed per backend id in the
  manifest; all of them are vkBasalt's.

The interface follows the same rule. No file under `src/` outside tests
compares a backend id with a literal: the Launch panel shows the overlay hint
from `inGameOverlay`, the Backends screen places the included-build panel by
`managedBuild` and shows `liveUpdates` as a row. Fixed text still names
vkBasalt: in the included-build panel, on About, in one message of the IPC
client and in the two "Live" tags of the preset editor. Those tags do not
consult `liveUpdates`.

## 10. Ports and implementations

The ports are defined and exported only in `application` (`application/ports.rs`);
`infrastructure` implements them and does not re-export them.

| Port | Implementation (infrastructure) | Used by |
|---|---|---|
| `CatalogRepository` | `JsonCatalogRepository` | every service except `ManagedBackendService` |
| `ShaderLibrary` | `LocalShaderLibrary` | `CatalogService` |
| `ExecutionEngine` | `LocalExecutionEngine` | `PostProcessingService` |
| `StarterLibrary` | `EmbeddedStarterLibrary` | `StarterContentService`, `PreviewService` |
| `PreviewRuntime` | `NativePreviewRuntime` | `PreviewService` |

Services receive them as trait objects. `PreviewService` receives the same
`StarterLibrary` instance as `StarterContentService`, and records a session's
final status through `PreviewRuntime::record_result` instead of writing files
itself.

Tests substitute doubles where a failure or a count has to be forced: for
`CatalogRepository`, `ExecutionEngine` and `PreviewRuntime` (for example, an
engine that starts nothing and counts the launches asked of it). The tests of
the application layer use a configurable fake backend (`FakeBackend` in
`test_support.rs`): a test sets its detection, declared capabilities, own
issues and plan, so the rules of resolution, live updates and in-game changes
are tested without either real adapter. A few tests per service, named "with
the real adapters", run the built-in ones end to end. `ShaderLibrary` and
`StarterLibrary` have no double; they are tested through their real
implementations on temporary directories.

## 11. Bundled payloads and file safety

The included vkBasalt build, the vkmark preview tool and the included effects
are embedded in the binary and materialized into private, revisioned
application-data directories. `fs_guard.rs` provides the shared rules: absolute
roots without `..`, directory chains without symbolic links, bounded
regular-file reads, exact byte comparison, and publishing through a complete
temporary file.

Two placements exist, and they differ on purpose:

- **Payload files** are hard-linked into place, so an existing file is never
  replaced. A file that differs from the embedded bytes is preserved and blocks
  use.
- **Basalto's own records and generated files** (the catalog, the included
  build's selection record, each generated configuration) are renamed over the
  previous version.

Either way an interrupted write never leaves a partial file at the final path.

The self-check of embedded bytes runs once per process. Installed files are
verified on every use; that verification is not cached. Details:
[docs/BACKENDS.md](docs/BACKENDS.md#included-managed-build),
[docs/INCLUDED_CONTENT.md](docs/INCLUDED_CONTENT.md),
[docs/PREVIEW.md](docs/PREVIEW.md).

## 12. Preview

`PreviewService` runs a fixed scene twice, without and with a preset, through
the one backend the composition root passes it (section 9). The catalog is
read, never written, and the session holds the lifecycle guard for its whole
run.

The plan is made with the shared pieces, not with the launch path. The service
calls the evaluation of section 6 and requires `Supported`, which is stricter
than a launch: a `Partial` result is refused. It then checks that the backend
is available and calls the backend's `prepare`. It does not use the registry's
resolution and never calls `offer_in_game`.

`NativePreviewRuntime` runs that plan through its own `LocalExecutionEngine`,
so the write-root checks and the shell-free start are those of a launch. It has
two presentations: a live split window (a separate GTK helper hosting two
Vulkan surfaces, [docs/PREVIEW.md](docs/PREVIEW.md#how-it-works)) and frames
captured on private Xvfb displays. `preview_scene.rs` holds what both share:
starting the scene, supervising it and keeping its logs and results. Sessions
are bounded in time, own their child processes and retain logs.

## 13. Concurrency and the Tauri boundary

`ApplicationLifecycle` (`application/lifecycle.rs`) allows one guarded
operation at a time. It never waits: a second request fails at once with a
conflict message ([docs/SAFETY.md](docs/SAFETY.md#what-protects-your-files)). The
composition root gives one instance to all five services. It covers Basalto's
operations, not the lifetime of a launched game, and holds no per-game
protection.

Not guarded: the backend listing (a read-only probe), `launch_status`, and the
preview's `status`, `stop` and `image`.

Commands are thin adapters that run the service on a blocking worker:

```rust
#[tauri::command]
pub async fn prepare_preset(state: State<'_, AppState>, request: PrepareRequest)
    -> Result<PreparationResult, AppErrorDto> {
    let service = state.post_processing.clone();
    blocking(move || service.prepare(request)).await
}
```

`launch_status` is the one synchronous command: it reads a map and returns.

Errors cross IPC as `AppErrorDto { code, message }`. The interface displays the
message and does not read the code. `src-tauri/capabilities/default.json`
grants `core:default`, `core:window:allow-destroy`, `dialog:allow-open` and
`dialog:allow-message`. The shell also holds an exclusive lock on
`basalto.instance.lock` for the whole run, so a second Basalto instance on the
same data refuses to start.

## 14. Persistence

The catalog is one schema-versioned JSON document (`JsonCatalogRepository`),
validated on load and before every save, and written through a temporary file
renamed over the previous one. It must be a regular file of at most 32 MiB;
anything else is refused and existing data is preserved. The repository is
behind a port, so storage remains replaceable.

## 15. Frontend organization

```text
src/app/          App.tsx (shell, navigation, catalog and backend state), WorkspaceSafety.tsx,
                  styles.css (Tailwind entry: @theme tokens, base, native controls)
src/components/   ui.tsx: the shared primitives (btn, Icon, Label, Hint, Page, Card, Row, Tag,
                  StatusTag, Message, Notice, Field, Tabs, Drawer, Menu, …)
src/features/
  games/          GamesView, GameForm, LaunchPanel, labels.ts
    launch/       the Launch panel's hooks (usePreparation, useLaunch, useInGameChanges,
                  useNativeQueue) and components (Readiness, PlanSummary, LaunchActions,
                  LaunchResult, BackendComparison, IssueList)
  presets/        PresetsView (the list or the editor), PresetList, PresetEditor, EffectInspector,
                  EffectControls, useLiveDraft, presetDraft.ts, parameters.ts
  shaders/        ShadersView, formats.ts
  preview/        PreviewView, previewFrames.ts
  backends/       BackendsView, ManagedBackendPanel
  about/  setup/  AboutView; SetupStrip
  library/        shared by the screens above: PathPicker, useLibraryList, useStarterContent,
                  starterContent.ts, liveUpdate.ts
src/services/     basalto.ts: the only IPC client and, apart from its own test, the only file
                  that imports Tauri; errors.ts: messageOf
src/types/        TypeScript mirrors of the IPC types
src/test/         helpers shared by the tests
```

The interface never interprets backend formats, launch arguments or
configuration syntax; it displays capabilities, compatibility and plans
produced by Rust. In browser mode (`npm run dev`) the client returns an empty
catalog and no backends.

Native operations are coordinated in three places. None of them is a queue for
the whole interface:

- **`WorkspaceSafety.run`** (`src/app/WorkspaceSafety.tsx`) is a lock, not a
  queue. While an operation it wraps is pending, or while a preview is active,
  a second call is refused with a message, and `App.tsx` disables the page
  content. Catalog loads and mutations, the launch check, the backend
  comparison, the launch, starting a preview, file dialogs and the
  included-build actions go through it.
- **`useNativeQueue`** (`src/features/games/launch/useNativeQueue.ts`) is a
  promise chain owned by one open Launch panel. Its launch check, in-game
  check, comparison and launch run one after another.
- **`useLiveDraft`** (`src/features/presets/useLiveDraft.ts`) keeps its own
  chain for unsaved-edit updates, sent 250 ms after the last change; a save
  waits for it.

Outside all three: the preview status poller (the only one, in
`WorkspaceSafety`) and frame reads, the Launch panel's exit checks, and the
readiness and included-build reads of Preview, About and Backends. Two native
requests can therefore overlap. When both are guarded operations, the Rust
lifecycle answers the second with a conflict (section 13).

`WorkspaceSafety` also owns the unsaved-draft guard, the confirmation dialogs
(only an explicit yes authorizes an action), the protection against closing
the window with unsaved work, and the running-preview banner.

## 16. Testing

- **Core** (`cargo test --workspace`): unit tests beside the code they test,
  with shared builders in `test_support.rs`: domain validation, the capability
  check and each adapter's own rules and plans, resolution, live updates,
  payload integrity, file guards and persistence (including catalogs written
  by older versions). The integration tests in
  `tests/backend_extension.rs` add a backend from outside the crate
  (section 9).
- **Frontend** (Vitest + jsdom): interaction tests for locking, drafts,
  confirmation, launch, import and preview behavior.
- **Scripts** (`npm run test:scripts`) and opt-in native harnesses
  (`crates/basalto-core/examples/`, `npm run test:native`,
  `npm run test:desktop`) on private displays. The gate compiles the harnesses
  and never runs them.
- `npm run validate` runs the offline gate
  ([docs/RUNNING.md](docs/RUNNING.md#quality-gate)).

## 17. Key decisions

1. The core is a separate crate without Tauri, so the architecture is testable
   without a desktop.
2. `src-tauri` is the composition root and IPC transport; commands delegate to
   services.
3. Backends produce plans instead of executing them; shared execution restricts
   writes and launches without a shell.
4. Ports are defined by the application layer and implemented by infrastructure.
5. One aggregate JSON catalog with cross-reference validation keeps
   persistence simple and consistent.
6. Imported shader sources live in an application-managed library; deletion
   removes the managed copy only after the catalog update succeeds.
7. Each backend declares its own output roots; the composition root aggregates
   them without knowing backend file layouts.
8. Preparation writes nothing; apply plans again and requires acceptance for
   partial compatibility.
9. A backend declares what it can do and the application enforces it, so the
   compatibility rules that all backends share are written once.
10. What only one backend has (live updates, an overlay, an included build) is
    a fact its detection reports, so the application and the interface read
    the fact instead of the backend's name.
