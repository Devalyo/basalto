# Basalto

Basalto is a Linux desktop application for managing game shaders and
post-processing presets. Linux games can be post-processed by several
mechanisms, each with its own configuration files, launch options and limits.
Basalto keeps games, shaders and presets in one model and hands the
mechanism-specific work to backend adapters, so you do not have to learn each
one. It is built with a React and TypeScript interface (Tailwind CSS), a Tauri 2
desktop shell and a Rust core ([ARCHITECTURE.md](ARCHITECTURE.md)).

## What it does

- **Games:** register a game by its executable, then choose a preset and a
  backend for it and launch it from Basalto.
- **Shaders:** import ReShade FX and LUT files into a managed library.
  23 original effects are included, among them color-vision assist and
  simulation.
- **Presets:** ordered effects with their values; 7 included templates to copy
  and edit, with sliders for the included effects' controls.
- **Backends:** [vkBasalt](https://github.com/DadSchoorse/vkBasalt), a Vulkan
  layer, of which Basalto includes its own build, on by default; and
  [Gamescope](https://github.com/ValveSoftware/gamescope), a compositor. Each
  backend declares what it supports, and Basalto explains why a preset can or
  cannot run through it, or picks a backend for you.
- **With the included vkBasalt build:** changes to a preset reach a game that
  is already running, and an in-game overlay, opened with End, switches presets
  and adjusts effects.
- **Preview:** compares a preset side by side with the original on a bundled
  vkmark scene, without a game.

Basalto downloads nothing at run time and writes only in its data directory and
in Gamescope's effect directory ([docs/SAFETY.md](docs/SAFETY.md)). It has been
run on one Linux distribution, with Mesa's software Vulkan driver and on one
Intel GPU with Mesa drivers: through vkBasalt with Vulkan test programs
(`vkcube`, vkmark) and one Vulkan game, and through Gamescope, nested in a
Wayland desktop session on that GPU, with `vkcube` and an OpenGL test program.

## Requirements

- Linux on x86-64 with glibc 2.38 or newer and a libstdc++ that provides
  CXXABI 1.3.15: the included vkBasalt build and preview tool are built for
  that, and Basalto checks the host's libraries before enabling them.
- WebKitGTK 4.1, recent enough for the interface's CSS (cascade layers,
  `@property`, `color-mix()`).
- A Vulkan driver. vkBasalt applies only to games that render through Vulkan.
- For the preview: an X11 or XWayland session and GTK 3, or Xvfb and
  ImageMagick for its captured mode.
- Optional: Gamescope, from your distribution.

## Build, install and run

There is no prebuilt release. You need Node.js 22.12 or newer,
[rustup](https://rustup.rs/), a C compiler and the
[Tauri 2 Linux prerequisites](https://v2.tauri.app/start/prerequisites/#linux).

```bash
rustup toolchain install 1.98.1 --profile minimal --component clippy,rustfmt
npm ci                   # locked JavaScript dependencies
npm run doctor           # read-only prerequisite check
npm start                # the desktop app in development mode
npm run desktop:build    # .deb and .rpm under target/release/bundle/
sudo apt install ./target/release/bundle/deb/Basalto_0.1.0_amd64.deb
cargo fetch --locked     # the gate runs offline: fetch the crates first
npm run validate         # script tests, license notices, TypeScript and frontend
                         # tests, frontend build, Rust fmt, Clippy and tests
```

CI also publishes a Debian package as the `basalto-debian-amd64` artifact of
each run. In the app, **Preview → Start preview** shows an included preset at
work; **Presets → Included → Use** makes an editable copy, and a game's
**Launch** tab applies it. Setup, commands, native checks and troubleshooting:
[docs/RUNNING.md](docs/RUNNING.md).

## Documentation

| Document | Contents |
|---|---|
| [RUNNING.md](docs/RUNNING.md) | Setup, commands, first run, native checks, troubleshooting |
| [BACKENDS.md](docs/BACKENDS.md) | vkBasalt, Gamescope and the included vkBasalt build |
| [INCLUDED_CONTENT.md](docs/INCLUDED_CONTENT.md) | Included effects and templates, their controls, updates |
| [COMMON_EFFECTS.md](docs/COMMON_EFFECTS.md) | What the included effects' reference runs cover |
| [LIVE_PARAMETERS.md](docs/LIVE_PARAMETERS.md) | Changes that reach a running game |
| [OVERLAY.md](docs/OVERLAY.md) | The in-game overlay |
| [PREVIEW.md](docs/PREVIEW.md) | The preview and the bundled vkmark |
| [SAFETY.md](docs/SAFETY.md) | What Basalto writes, where, and what protects your files |
| [LICENSING.md](docs/LICENSING.md) | Third-party components and their licenses |
| [ARCHITECTURE.md](ARCHITECTURE.md) | How the code is organized |

## License

Basalto is released under the MIT License; see `LICENSE`.

Third-party components keep their own licenses. The Rust crates and npm
packages compiled into the application are listed with their license texts in
[THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt). The included vkBasalt and
vkmark builds carry their upstream licenses and notices, shown on **About**. No
third-party shader pack is included. Details: [docs/LICENSING.md](docs/LICENSING.md).
