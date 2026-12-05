# Live parameters

With a game running through the included vkBasalt build, a change to its preset
shows in the game without a restart. Other backends apply changes at the next
launch.

## What reaches a running game

- **Editing a preset** that is assigned to the game: moving a slider, turning an
  effect on or off, adding, removing or reordering effects. Unsaved edits are
  sent 250 ms after the last change, and the editor shows "Live · <game>" next
  to Save. Leaving the editor without saving sends the saved preset back.
- **Saving a preset.** The confirmation adds "Live for <game> if running.", or
  "Not live for <game>: <reason>" for a game that could not be updated.
- **Changing the game's preset** in its Launch tab, including **None**, which
  turns the effects off.

The layer looks for a change every 30 presented frames (half a second at 60
frames per second), then rebuilds its effect chain. Basalto does not track which
games are running: "Live for … if running" names every game whose configuration
was rewritten through a backend that updates running games.

A change made in Basalto replaces any unsaved change made in the game's overlay
([OVERLAY.md](OVERLAY.md#how-it-talks-to-basalto)).

## How it works

**In the layer.** vkBasalt compiles the configured values into its pipelines, so
a new value needs new pipelines. The patch
[`live-reload.patch`](../third-party/vkbasalt/live-reload.patch) adds the option
`liveReload = True`. With it, the layer checks the configuration file's
modification time every 30 presents. When the file changed, it reads it again,
waits for its queue to go idle and rebuilds each effect chain in place. The
images between effects belong to the chain and are reallocated with it, so the
number of effects can change; an empty effect list passes the image through.
Without the option the layer behaves as upstream vkBasalt.

**In Basalto.** The vkBasalt adapter always writes `liveReload = True` (other
vkBasalt builds ignore unknown options). Its detection reports live updates
only while the included build is the vkBasalt in use. The application service
has three operations, each a thin Tauri command:

| Command | When |
|---|---|
| `apply_preset_draft_live` | An unsaved edit of a saved preset; validated, never stored |
| `apply_preset_live` | After a preset was saved, for every game it is assigned to |
| `apply_game_live` | After a game's preset changed; no preset turns the effects off |

Each resolves the game's backend as a launch would, except that a preset with no
enabled effect is accepted, and writes the plan's files through the execution
engine without starting a process. A file is written to a temporary file and
renamed over the old one, so the layer never reads a half-written configuration.
The configuration path is per game, so no session registry is needed: for a game
that is not running, the file is what its next launch would write anyway.

For a backend without live updates, an unsaved edit is not written, and a saved
change is written for the next launch. Gamescope's plan has no generated file,
so nothing is written for a game that uses it. A failure for one game is
reported with its reason, and the other games are still updated.

## Limits

- A game reloads only if it was launched with the current included build. A game
  started with a system vkBasalt or an earlier revision keeps its effects until
  its next launch.
- Switching a game to another backend needs a relaunch. Preview runs are not
  updated.
- Each change recompiles the effects and creates new pipelines, so the game may
  stutter briefly, more so with large shaders.
- Not tried: games with several swapchains, games that present from several
  threads at once, and drivers without `VK_KHR_swapchain_mutable_format` (the
  layer then adds a copy at the end of the chain).

## Rebuild time

The layer times its own rebuild. It reads a monotonic clock before it waits for
the queue to go idle and again when the new chain is built, and logs
`live reload: applied <config> in <n> ms` (whole milliseconds, truncated). The
interval covers the queue wait, discarding the old chain, compiling the effects
and creating the pipelines. It does not cover reading the file or the wait of up
to 30 frames until the change is noticed.

[`live_reload_timing`](../crates/basalto-core/examples/live_reload_timing.rs)
launches `vkcube` through Basalto's core with the included build and sends
unsaved edits one at a time. Each edit changes the Exposure value and cycles the
chain through one, two and three effects (Exposure, Monochrome, Sepia). After
each edit it waits for the layer's log line, checks that exactly one rebuild
happened, and finally prints the minimum, median and maximum per chain length.
The argument is the number of edits (default 30). With a private display (see
[RUNNING.md](RUNNING.md#native-check-programs)):

```sh
Xvfb :99 -screen 0 800x600x24 -nolisten tcp &
env WAYLAND_DISPLAY=basalto-private-no-wayland DISPLAY=:99 \
  cargo run --locked --offline -p basalto-core --example live_reload_timing -- 30
```

Add `VK_DRIVER_FILES=<ICD file>` to choose a driver. On Mesa's software driver,
a rebuild of one to three included effects takes a few milliseconds and grows
when the CPU runs slower, for example on battery power.

## End-to-end check

[`live_parameters_smoke`](../crates/basalto-core/examples/live_parameters_smoke.rs)
launches `vkcube` through the included build with Exposure at −1.5 stops, then,
each after a captured frame appears: an unsaved edit to +1.5 stops that adds
Monochrome, an unsaved edit that turns both off, and a saved +1.5 stops without
Monochrome. It needs
Xvfb, `vkcube` and Mesa's screenshot layer, set to capture frames 240, 600, 960
and 1320 into the directory the program watches:

```sh
frames=$(mktemp -d)
Xvfb :93 -screen 0 800x600x24 -nolisten tcp &
env WAYLAND_DISPLAY=basalto-private-no-wayland DISPLAY=:93 \
  VK_INSTANCE_LAYERS=VK_LAYER_MESA_screenshot \
  VK_LAYER_MESA_SCREENSHOT_CONFIG="frames=240/600/960/1320,output_dir=$frames" \
  cargo run --locked --offline -p basalto-core --example live_parameters_smoke -- "$frames"
```

The four frames show a dark cube, a bright gray one, the plain cube and a
bright cube in color.
