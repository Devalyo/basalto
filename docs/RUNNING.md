# Running Basalto

## Setup

You need:

- Linux on x86-64 with glibc 2.38 or newer (the included vkBasalt build and
  preview tool are built for it);
- Node.js 22.12 or newer, with npm;
- [rustup](https://rustup.rs/) and the Rust toolchain pinned in
  `rust-toolchain.toml` (1.98.1, with Clippy and rustfmt);
- a C compiler and the
  [Tauri 2 Linux prerequisites](https://v2.tauri.app/start/prerequisites/#linux),
  among them the WebKitGTK 4.1, GTK 3 and OpenSSL development files. On Debian
  or Ubuntu, the CI workflow installs:

  ```bash
  sudo apt-get install libwebkit2gtk-4.1-dev build-essential curl wget file \
    libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
  ```

Then, in the repository:

```bash
rustup toolchain install 1.98.1 --profile minimal --component clippy,rustfmt
npm ci                # the locked JavaScript dependencies
npm run doctor        # read-only check; fix any MISSING line
npm start             # the desktop app in development mode
```

The npm scripts set `RUSTUP_AUTO_INSTALL=0`, so rustup never installs the pinned
toolchain on its own: install it first, as above. They use the `cargo` on your
`PATH`, with `$CARGO_HOME/bin` first when `CARGO_HOME` is set. The first
`npm start` downloads the crates and compiles for several minutes. Start it
from a graphical session.

`npm run doctor` checks Linux, Node.js, npm, `rustc`, `cargo`, `cc`, the
installed frontend tools and the GTK 3 (3.24 or newer), WebKitGTK 4.1 (2.40 or
newer) and OpenSSL development files. It also reports whether the optional
`vkcube`, `vulkaninfo`, `gamescope`, `xvfb-run` and `import` are present. It
installs and downloads nothing, and it does not test a display or a backend.

The Rust crates form one Cargo workspace at the root (`crates/basalto-core` and
`src-tauri`), with one `Cargo.lock` and one `target/`.

## Commands

| Command | What it does |
|---|---|
| `npm start` | The desktop app in development mode, with frontend reload |
| `npm run desktop:build` | Release binary and `.deb` and `.rpm` packages; installs nothing |
| `npm run desktop:run` | Starts the existing `target/release/basalto` without rebuilding, on your normal data |
| `npm run doctor` | Read-only prerequisite check |
| `npm run validate` | The offline quality gate ([below](#quality-gate)) |
| `npm run check` | TypeScript and the frontend tests |
| `npm test` | The frontend tests in watch mode |
| `npm run test:scripts` | Tests of the npm wrapper scripts and the license generator |
| `npm run licenses` | Regenerates `THIRD_PARTY_LICENSES.txt`; `-- --check` only compares ([LICENSING.md](LICENSING.md#third_party_licensestxt)) |
| `npm run build` | The frontend bundle only |
| `npm run dev` | The interface in a browser, without data or native operations; actions that need them ask for the desktop app |
| `npm run test:native` | The vkBasalt smoke check ([below](#vkbasalt-smoke-check)) |
| `npm run test:desktop` | Captures the release binary's first window on a private display ([below](#desktop-startup-capture)) |

`npm start -- --help` prints the launcher's help. Other arguments to `npm start`
and `npm run desktop:build` go to the Tauri CLI unchanged.

## Quality gate

From a fresh clone, after the setup above:

```bash
npm ci
cargo fetch --locked
npm run validate
```

`npm run validate` runs Cargo with `--offline --locked`, so the crates must be
fetched first; `cargo fetch --locked` does that, as the CI workflow does. The
gate then needs no network. It runs, in order: the script tests; the check that
`THIRD_PARTY_LICENSES.txt` matches the lock files; TypeScript and the frontend
tests; the production frontend build; `cargo fmt --check`; Clippy with warnings
as errors on every target of the workspace, which compiles the native check
programs without running them; and the Rust tests. It launches no game and
leaves your Basalto data alone.

The license check prints the Rust version into the file it compares, so the
gate passes only with Rust 1.98.1. CI (`.github/workflows/ci.yml`) runs the gate
and builds a Debian package, published as the `basalto-debian-amd64` workflow
artifact.

## Building and installing packages

`npm run desktop:build` writes the binary to `target/release/basalto` and the
packages to `target/release/bundle/deb/` and `target/release/bundle/rpm/`.
Install one with your package manager, for example:

```bash
sudo apt install ./target/release/bundle/deb/Basalto_0.1.0_amd64.deb
```

The packages depend on Xvfb, ImageMagick, the Vulkan loader, XCB ICCCM, zlib,
glibc 2.38 or newer and libstdc++ 13.1 or newer. The included vkBasalt build also
needs a libstdc++ that provides CXXABI 1.3.15; Basalto checks that when the
build is enabled. `npm run desktop:run` starts the
built binary without installing or rebuilding it.

## First run

1. Start Basalto. **Shaders** lists the 23 included effects, and the vkBasalt
   card on **Backends** shows the included build *Enabled*.
2. **Preview** → choose the Monochrome preset → **Start preview**. A window shows
   the original and the preset side by side ([PREVIEW.md](PREVIEW.md)).
3. **Presets → Included → Use** on a template gives you an editable copy. Select
   an effect, move its sliders, **Save**.
4. **Games → Add game**: a name, the executable (for example `/usr/bin/vkcube`),
   **Native**, **Vulkan**. The game's **Launch** tab opens: choose the preset and
   leave the backend on **Automatic**. Read the check and the **Changes** list
   (the files the launch writes) before you launch.
5. **Launch** reports "Process started" with the PID. Basalto does not see the
   game's image, so this says the process started, not that the effects
   rendered: look at the game. If the game exits within ten seconds, the result
   says *Exited*, with the exit code and the logs to read.
6. With the included vkBasalt build, edits to the preset reach the running game
   ([LIVE_PARAMETERS.md](LIVE_PARAMETERS.md)), and **End** in the game opens the
   overlay ([OVERLAY.md](OVERLAY.md)).

Try a disposable program such as `vkcube` before an important game. Your data
stays in the data directory ([SAFETY.md](SAFETY.md)); the browser mode
(`npm run dev`) has none.

## Native check programs

Seven programs in [`crates/basalto-core/examples/`](../crates/basalto-core/examples/)
run real graphics through Basalto's core. None reads or changes your Basalto
data: each creates a temporary directory, prints its path and keeps it, and
enables the included vkBasalt build there (`vkbasalt_smoke` only with
`--managed-backend`). Run one from the repository root:

```bash
cargo run --locked --offline -p basalto-core --example <name> -- <arguments>
```

| Program | What it checks | Arguments | Needs |
|---|---|---|---|
| `vkbasalt_smoke` | The real preparation for an isolated `vkcube`, then ten frames without and ten with the effect | Through `npm run test:native` ([below](#vkbasalt-smoke-check)) | `vkcube`, a Vulkan driver, a display |
| `gamescope_smoke` | The included Monochrome effect applied through the service in one scenario; prints each backend's check and the plan, launches, stops, and reports whether Gamescope's copy was removed | `glxgears-gamescope`, `vkcube-vkbasalt` or `vkcube-gamescope`, then seconds (default 8; `0` prints the plan without launching) | `gamescope`, `glxgears`, `vkcube`; for the Gamescope scenarios, your desktop session |
| `live_parameters_smoke` | Live updates end to end | A directory for captured frames | Xvfb, `vkcube`, Mesa's screenshot layer ([LIVE_PARAMETERS.md](LIVE_PARAMETERS.md#end-to-end-check)) |
| `live_reload_timing` | How long the layer takes to rebuild after a live update | Number of edits (default 30) | A display, `vkcube` ([LIVE_PARAMETERS.md](LIVE_PARAMETERS.md#rebuild-time)) |
| `overlay_smoke` | The in-game overlay end to end | A directory for signal files | A display, `vkcube`, a way to send X key events such as `xdotool` ([OVERLAY.md](OVERLAY.md#end-to-end-check)) |
| `preview_smoke` | The preview service and runtime for one scene | Scene, mode, template ([PREVIEW.md](PREVIEW.md#developer-checks)) | Captured modes: Xvfb, `import`. Window modes: a graphical session, GTK 3 |
| `common_effects_smoke` | Every included effect through the preview service; writes `qualification.json` | `defaults` (default) or `bounds` ([INCLUDED_CONTENT.md](INCLUDED_CONTENT.md#developer-checks)) | Xvfb, `import`, a Vulkan driver |

For the programs that take the display from the environment, use a private one
so that nothing opens on your desktop:

```bash
Xvfb :99 -screen 0 1280x720x24 -nolisten tcp &
env WAYLAND_DISPLAY=basalto-private-no-wayland DISPLAY=:99 \
  cargo run --locked --offline -p basalto-core --example live_reload_timing -- 30
```

- `WAYLAND_DISPLAY` names a socket that does not exist. Unsetting it is not
  enough: a program that finds it unset may fall back to the session's default
  Wayland socket and open on your desktop.
- Do not isolate such a run in a separate network namespace (`unshare -n`). The
  session's abstract X sockets are invisible there, so an Xvfb that picks a free
  display number, as the captured preview does, can take one in use and replace
  that display's socket file.
- `VK_DRIVER_FILES=<ICD file>` selects a Vulkan driver, for example Mesa's
  software driver from `/usr/share/vulkan/icd.d/`; the file name varies between
  distributions. Leave it out to use the default driver.
- `gamescope_smoke` is the exception: its Gamescope scenarios run nested in your
  real session.

### vkBasalt smoke check

`npm run test:native` runs `vkbasalt_smoke`. It needs `vkcube`, a Vulkan driver,
and either `--managed-backend` (the included build, in temporary data) or a
system vkBasalt the loader can find.

```bash
npm run test:native                                   # in your graphical session
npm run test:native -- --headless                     # on a private display
npm run test:native -- --headless --capture --managed-backend --starter-preset=monochrome
```

- `--headless` needs `xvfb-run`, Xvfb and `xauth`. `--capture` needs
  ImageMagick's `import` and is refused without `--headless`, so only a private
  display is photographed.
- `--starter-preset=<id>` takes an included template id
  ([INCLUDED_CONTENT.md](INCLUDED_CONTENT.md#preset-templates)); without it the
  check uses [`fixtures/shaders/BasaltoMonochrome.fx`](../fixtures/shaders/BasaltoMonochrome.fx).
- To test a vkBasalt you extracted yourself, set `VK_IMPLICIT_LAYER_PATH` to the
  directory of its manifest; the manifest must point at the actual library.

The check runs Basalto's real detection, resolution and preparation, then a
small runner (not the desktop's execution engine) starts `vkcube --wsi xcb` for
ten frames: once with vkBasalt disabled, once with the generated configuration,
each with a 15-second limit. It passes on exit code zero, vkBasalt's log lines
for effect creation and drawing, and no vkBasalt error line. It does not judge
the image: with `--capture`, it takes `before.png` and `after.png` from two
extra runs for you to compare (the cube's angle differs between them). Each run
keeps a `basalto-vulkan-smoke-*` directory in the system temporary directory
with the catalog, the detection, the plan, the configuration, the logs and
`result.json`.

### Desktop startup capture

`npm run test:desktop` starts the existing `target/release/basalto` on a private
X display with fresh XDG data, configuration and cache directories, checks
after four seconds that the process and its window exist, captures the display
and stops the app, all within 25 seconds. It needs Xvfb, `xvfb-run`, `xauth`,
ImageMagick's `import`, `xwininfo`, `timeout` and `sha256sum`, and rebuilds
nothing. It keeps a `basalto-desktop-smoke-*` directory with `binary.sha256`,
`desktop.png`, `windows.txt`, the logs and the XDG directories. A window does
not show that the page inside loaded: look at `desktop.png`.

## Using a system vkBasalt

With the included build turned off (**Backends → Disable native effects**),
Basalto uses a vkBasalt installed on the system, found through the Vulkan
loader's implicit-layer directories ([BACKENDS.md](BACKENDS.md#finding-vkbasalt)).
To point it at one elsewhere, start Basalto with `VK_IMPLICIT_LAYER_PATH` set to
the directory of its manifest:

```bash
VK_IMPLICIT_LAYER_PATH=/path/to/vkbasalt/layers npm start
```

A system vkBasalt has neither live updates nor the overlay. Basalto installs no
backend system-wide; Gamescope comes from your distribution.

## Troubleshooting

- **`rustc` or `cargo` missing, or "toolchain not installed":** install the
  pinned toolchain with rustup ([Setup](#setup)). Unset a `CARGO_HOME` or
  `RUSTUP_HOME` that points somewhere else.
- **Frontend tools missing:** run `npm ci`. No global Tauri CLI is needed.
- **The window does not open:** start from a terminal in your graphical
  session; a `DISPLAY` or `WAYLAND_DISPLAY` value does not mean the display can
  be reached.
- **Port 1420 in use:** stop the other development instance. The development
  server needs that port and does not pick another.
- **File watcher limit:** Vite does not watch `target/` or `src-tauri/`. Keep
  other large folders out of the source tree before raising system limits.
- **"another Basalto instance is already using this catalog":** close the other
  instance. Do not delete the lock file.
- **No backend available:** the app starts without one. If the included build's
  host check failed, **Backends** shows it *Not enabled*; **Enable native
  effects** repeats the check and shows the reason ([BACKENDS.md](BACKENDS.md#included-managed-build)).
- **A game's backend shows "· not found":** the game was saved with a backend
  that this version does not include. Its Launch tab
  says "backend <id> was not found", and live updates skip it with that reason.
  Choose **Automatic** or another backend in its **Backend** menu.
- **"Unable to load your library":** the catalog could not be read (invalid
  JSON, not a regular file, a symbolic link, or over 32 MiB). Basalto replaced
  nothing; keep a copy before you repair it, then **Retry loading**.
