# Backends

A backend is the mechanism that applies a preset to a game. Basalto has two:
**vkBasalt**, a Vulkan layer that runs inside the game's process, and
**Gamescope**, a compositor that runs the game inside its own window. Both sit
behind one Rust contract ([ARCHITECTURE.md](../ARCHITECTURE.md#5-backend-contract)):
each declares what it can do, checks its own rules and returns a launch plan,
and the rest of the application treats them alike.

## Choosing a backend

A game's **Launch** tab has a **Backend** menu:

- **Automatic** (the default) picks, among available backends that can run the
  preset, the one with the best result (Ready over Partial); on a tie, vkBasalt,
  which is registered first. "Resolves to …" under the menu names the choice.
- **vkBasalt** or **Gamescope** uses that backend, or explains why it cannot.

**Compare backends** shows how each backend judges the game and preset. The
**Backends** screen lists each backend's availability, where it was found and
what it supports; **Refresh detection** checks again.

The launch check ends in **Ready** (requirements met), **Partial** (warnings;
**Launch with warnings** asks for your explicit OK) or **Can't launch**, with
the reason, for example "Gamescope can't run this: …". **Compare backends**
shows Ready, Partial or Blocked per backend. The check covers requirements, not
rendering.

## What each backend supports

| Backends screen row | vkBasalt | Gamescope |
|---|---|---|
| Shader formats | ReShade FX, LUT .cube, LUT .png | ReShade FX |
| Effects | No limit, applied in preset order | Up to 1 |
| External textures | Yes (one texture folder per preset) | No |
| Depth buffer | No | No |
| Included effect controls | Yes | No: effects run at their defaults |
| Runtime shader controls | No | No |
| Updates a running game | Yes, with the included build | No: changes apply at the next launch |
| In-game overlay | With the included build ([OVERLAY.md](OVERLAY.md)) | No |
| Found by | The included build, or a layer manifest on the system | `gamescope` on `PATH` |

GLSL fragment shaders can be imported but neither backend runs them.
"Runtime shader controls" is a requirement an imported shader can declare; a
shader that declares it is blocked on both backends.

## Rules for both

- The launch target must start the game itself. A command that asks a running
  launcher to start it (`steam -applaunch <id>`, also through
  `flatpak run com.valvesoftware.Steam`) is blocked, because the game would
  start outside the process Basalto launches. Point the game at its executable.
- The game's program and working directory, and each enabled effect's file,
  include folders and texture folders, must exist.
- Basalto starts the program without a shell, with its output in two log files
  (shown under **Logs** after a launch). It sets up no compatibility layer: a
  game registered as running through one runs exactly as registered.

## vkBasalt

### How Basalto applies it

Basalto writes one configuration file per game,
`generated/vkbasalt/<game id>/vkBasalt.conf` under its data directory
([SAFETY.md](SAFETY.md)), and launches the game's own command with
`ENABLE_VKBASALT=1` and `VKBASALT_CONFIG_FILE` naming that file. The file lists
the enabled effects in preset order and the values of included effects'
controls. See the [vkBasalt project](https://github.com/DadSchoorse/vkBasalt)
for the format.

What the configuration can express sets these rules:

- one include folder and one texture folder shared by all effects of a preset;
  when no effect names an include folder, the first effect's own folder is
  used;
- one LUT file per preset;
- one technique per ReShade FX file (vkBasalt runs only the first). The check
  reads the source and does not evaluate preprocessor conditions;
- absolute paths without double quotes or line breaks.

The game's graphics API matters: **OpenGL** is blocked ("vkBasalt requires a
Vulkan rendering path."); **Direct3D** and **Unknown** give a warning, because a
translation to Vulkan cannot be confirmed before launch. Effects that need the
game's depth buffer are blocked.

### Finding vkBasalt

When the included build is enabled, Basalto uses it. Otherwise it looks for a
system install where the Vulkan loader looks for implicit layers: the
directories in `VK_IMPLICIT_LAYER_PATH` (which replaces the search) or
`VK_ADD_IMPLICIT_LAYER_PATH` (searched first), then `vulkan/implicit_layer.d`
under the XDG configuration and data directories, `/etc/vulkan/implicit_layer.d`,
`/usr/local/share/vulkan/implicit_layer.d` and
`/usr/share/vulkan/implicit_layer.d`. The manifest must be named `vkBasalt.json`
or `VkLayer_vkb_post_processing.json`. The
[Vulkan loader documentation](https://github.com/KhronosGroup/Vulkan-Loader/blob/main/docs/LoaderLayerInterface.md)
describes these directories.

### Included managed build

Basalto contains its own build of vkBasalt 0.3.2.10, revision
`0.3.2.10-basalto-6`: the upstream release with four patches
([`third-party/vkbasalt/`](../third-party/vkbasalt/README.md)). They leave out
FXAA, stop a crash when the X11 display for the toggle key cannot be opened, add
live reload ([LIVE_PARAMETERS.md](LIVE_PARAMETERS.md)) and add the in-game
overlay ([OVERLAY.md](OVERLAY.md)). The library is compiled into Basalto; nothing
is downloaded, and nothing is registered system-wide.

It is on by default. At each start Basalto enables it unless you turned it off:
it writes the build's files to `backends/vkbasalt/0.3.2.10-basalto-6/` under
the data directory, verifies them, asks the host's dynamic loader whether the
library's dependencies resolve, and records the choice in
`backends/vkbasalt/selection.json`. For each launch it puts the build's layer
directory first in `VK_ADD_IMPLICIT_LAYER_PATH` (or in `VK_IMPLICIT_LAYER_PATH`,
if you set that), for the game's process only.

What the vkBasalt card on **Backends** shows:

| State | Meaning and action |
|---|---|
| *Enabled*, **Disable native effects** | The normal state. Disabling affects future launches only and keeps the files; a system vkBasalt is then used if one is found. |
| *Not enabled*, **Enable native effects** | You turned it off, or the host check failed at start. Pressing the button repeats the check and shows the reason if it fails again. |
| *Not enabled*, **Enable updated build** | You turned off an earlier revision; this version includes a newer one. The earlier files are kept. |
| A warning and **Recheck readiness** | A file of the build is missing or changed, or the platform is not supported. The warning says which. |

**Build details and licences** opens **About → Included vkBasalt build**, with
the revision, destination, SHA-256 and the full third-party notices.

**Programs it can run.** The game must be registered as **Native** and its
program must be a 64-bit x86-64 Linux executable. A launch script (`#!`) is
accepted with a warning, because Basalto cannot see which program it starts;
effects appear only if that program is a 64-bit native Vulkan game. Anything
else (a 32-bit program, a game registered for a compatibility layer such as
Wine) is blocked; use a system vkBasalt install for those.

**Host requirements.** Linux x86-64 with glibc. The library needs symbol
versions up to GLIBC 2.38, GLIBCXX 3.4.32 and CXXABI 1.3.15, and the host's
libX11, libwayland-client, libxkbcommon, libstdc++ and libgcc, and a Vulkan
driver. None of these is bundled. On an older or different system, enabling fails with
the loader's explanation; a compatible system vkBasalt can be used instead.

**Integrity.** The expected SHA-256 of the library is the constant
`PAYLOAD_SHA256` in
[`managed_vkbasalt.rs`](../crates/basalto-core/src/infrastructure/managed_vkbasalt.rs).
The embedded bytes are checked against it, and the installed files are compared
with the embedded ones whenever the build is used. A changed file is kept, never
overwritten, and stops the build from being used. A new revision is written to a
new directory; earlier revisions' directories are left in place.
[`PROVENANCE.md`](../crates/basalto-core/assets/backends/vkbasalt/PROVENANCE.md)
lists the source, the patches, the build tools and the hash.

**Effects that do not compile.** The included build compiles every ReShade FX
effect before it builds the effect chain. One that fails is left out, and the
game's log says "effect … did not compile and is left out". Basalto does not see
this: the Launch tab still shows Ready. The log is the **Errors** file under
**Logs** in the launch result.

## Gamescope

### How Basalto applies it

For a preset with one enabled ReShade FX effect, Basalto copies the effect to
`~/.local/share/gamescope/reshade/Shaders/basalto_<shader id>.fx` and runs:

```text
gamescope --reshade-effect basalto_<shader id>.fx -- <program> <arguments>
```

Gamescope resolves that directory from `HOME`, not from `XDG_DATA_HOME`, so
Basalto does too. No other Gamescope option is passed. Gamescope runs nested in
your desktop session; if it exits right after starting, the Launch tab says so
and points to its error log. See the
[Gamescope project](https://github.com/ValveSoftware/gamescope).

### What it supports

- One enabled effect, ReShade FX only, at its default values: a preset with a
  parameter override is blocked.
- No include folders and no textures: an effect that declares either is blocked.
- No depth buffer. An **Unknown** graphics API gives a warning; OpenGL, Vulkan
  and Direct3D games are all accepted, since Gamescope composites the window.
- No live updates and no overlay: a change applies at the next launch.

### The effect copy

The copy lives as long as the launch. Basalto removes it when the game exits,
unless another game launched in the same session still uses it, and only if it
is still a regular file in that directory. If Basalto is closed before the game,
the copy stays; the next launch of that effect through Gamescope replaces it and
removes it afterwards. The directories Basalto creates there stay, since they
are Gamescope's standard location. Saving a preset writes nothing for a game
that uses Gamescope.
