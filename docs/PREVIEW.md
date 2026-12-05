# Preview

**Preview** runs a fixed scene twice, without and with a preset, through
vkBasalt, so you can see an effect without registering a game. Your library is
read, never changed. It is a side-by-side check of a preset, not a renderer of
its own and not a benchmark.

## Using it

Open **Preview** from the sidebar, or press **Preview** on a preset (included
or yours; in the editor, save first). Choose:

- **Preset**: one of the seven included templates (used directly, no copy is
  made) or one of your saved presets;
- **Scene**:

  | Scene | Shows | Tool |
  |---|---|---|
  | Texture detail (default) | A moving color-pattern cube: edges and fine detail | Bundled vkmark |
  | Shaded knot | Lit geometry: gradients, highlights, contrast | Bundled vkmark |
  | Desktop scene | Layered imagery and color: saturation, monochrome | Bundled vkmark |
  | Vulkan cube | A small fallback scene; captured frames only | `vkcube`, if installed |

- **Mode**:
  - **Live window**: a separate window with **Original** and **Preset applied**
    side by side, both rendered directly through Vulkan, for up to 60 seconds.
    **Stop preview** in either window, Escape or closing the window ends it. No
    images are kept.
  - **Captured frames**: both scenes run for 20 seconds on two private 800×600
    displays; Basalto samples their frames, at most about six per second, and
    keeps the final pair.

Then **Start preview**. One preview runs at a time. While it runs, a banner with
**Stop preview** stays on the other screens and editing is paused; leaving the
Preview screen does not stop it, and coming back shows the running session.
Closing Basalto stops it. Monochrome makes a first comparison easy to see.

A preset must be fully supported by vkBasalt: a preset with warnings (Partial)
or a blocking issue is refused rather than run with effects left out.
**Requirements** lists what the host is missing, with **Recheck readiness**;
**Run details and logs** shows the run's directory and logs.

## Requirements

| Mode | Needs |
|---|---|
| Both | vkBasalt available (see **Backends**) and a Vulkan driver. For the bundled scenes: Linux x86-64 with glibc (GLIBC 2.38, GLIBCXX 3.4.32) and the host's Vulkan loader, XCB ICCCM and zlib |
| Live window | Basalto started in an X11 or XWayland session; GTK 3 on the host |
| Captured frames | Xvfb and ImageMagick's `import` |

The Debian and RPM packages declare Xvfb and ImageMagick. Basalto never installs
host tools. Captured mode asks each private display to stop with the system's
`kill` program and kills it after two seconds; without `kill` it is killed at
once and its socket file stays behind.

## Bundled vkmark

The scenes come from vkmark 2025.01 (LGPL-2.1-or-later), included as a separate
executable, not linked into Basalto. The payload, revision
`2025.01-basalto-window-3`, is compiled into Basalto and written to
`preview-tools/vkmark/2025.01-basalto-window-3/` in the data directory when a
preview first starts. It contains:

- vkmark, its XCB plugin and private copies of Assimp, Draco, pugixml and
  minizip;
- original scene assets (a color cube, a shaded trefoil, layered discs); the
  upstream models and textures are left out;
- `basalto-preview-window`, Basalto's GTK 3 helper that hosts the two scene
  surfaces in one window (GTK comes from the host), with its fonts;
- the complete modified vkmark source (`source.tar.gz`), the build recipe and
  every license text.

Every file has its SHA-256 in
[`vkmark_files.rs`](../crates/basalto-core/src/infrastructure/vkmark_files.rs)
and is checked before use. A changed file is kept and blocks the preview. A new
revision goes to a new directory; old ones stay. The vkmark change, the helper's
source and the packaging script are in [`third-party/vkmark/`](../third-party/vkmark/BUILD.txt).
**About → Preview scenes** shows the revision, the directory and the licenses.

## How it works

The preview service plans the scene like a game launch: it runs the shared
compatibility evaluation, requires Ready, and calls the vkBasalt adapter's
`prepare`. It does not use automatic resolution, and nothing is offered to the
in-game overlay. The plan runs through its own execution engine, so file writes
and the shell-free start follow the same rules as a launch. The interface sends
only fixed choices (scene, mode, preset); no executable, display or path crosses
IPC.

In the live window, a helper process owns the window; each vkmark process draws
into one of its two child surfaces. Basalto supervises the helper and both
scenes and stops them in order. In captured mode, each scene runs on its own
private X display, and only those displays are captured, never yours.

A run keeps `previews/<run id>/` in the data directory: `plan.json`,
`result.json`, the logs and, in captured mode, `baseline.png` and `applied.png`.
Its vkBasalt configuration goes to `generated/vkbasalt/<run id>/`. These files
are not deleted automatically.

## Limits

- vkBasalt only: Gamescope previews are not implemented.
- The live window needs X11 or XWayland; it does not embed native Wayland
  surfaces. Its 4:3 panes are sized when it opens and do not resize.
- The two scenes animate independently; frames are not synchronized.
- A running preview does not receive live updates; start it again after saving.
- Escape pressed while the pointer is over a scene pane reaches vkmark, which
  exits, so the run reports *failed* instead of *stopped*.
- After a crash or a forced kill, a run is not recovered, and earlier runs
  cannot be browsed in the app.
- The private displays keep the preview off your screen; they are not a
  security sandbox. Use shaders you trust.

## Developer checks

[`preview_smoke`](../crates/basalto-core/examples/preview_smoke.rs) runs the
preview service and runtime with a fresh temporary data directory and fails if
a catalog is written:

```bash
cargo run --locked --offline -p basalto-core --example preview_smoke -- texture
cargo run --locked --offline -p basalto-core --example preview_smoke -- texture cancel
cargo run --locked --offline -p basalto-core --example preview_smoke -- shading window-cancel
```

Arguments: a scene (`cube`, `texture`, `shading` or `desktop`; default `cube`),
a mode (`cancel`, `cancel-live`, `window`, `window-cancel` or `window-close`;
anything else runs a full captured comparison) and an included template
(default `monochrome`). Captured runs need Xvfb and `import` and must show
changing frames in both panes. Window modes need a graphical session and open a
visible window; `window-close` waits for you to close it.
