# In-game overlay

In a game running through the included vkBasalt build, **End** shows a small
keyboard panel over the game. It switches presets, turns effects on and off,
adds effects from your library and changes the values of included effects.
Presets stay in Basalto: the game only proposes changes, which you
save or discard in Basalto. System vkBasalt installs and Gamescope have no
overlay.

## Using it

```text
BASALTO  Warm
Preset   ◀ Warm* ▶          ← presets that can run on this game
on   Sepia
     Mix  [=====     ] 0.65
on   Monochrome             ← added in the game
+ Add  ◀ Vignette ▶         ← effects from the library
```

| Key | Action |
|---|---|
| End | Show or hide the panel |
| Up / Down | Move between rows |
| Left / Right | Preset row: previous or next preset (wraps). Value row: one step, ten with Shift; held keys repeat. Add row: browse the library |
| Space | Effect row: turn the effect on or off. Add row: add the shown effect at the end |
| Delete | Remove the selected effect |
| Home | vkBasalt's own toggle: all effects off or on |

The image changes a moment after the last key. A `*` after the preset name marks
changes made in the game. When Basalto's window is focused again, the game's
**Launch** tab shows them, for example "Changed in game: Preset Overlay check →
Warm · Added Monochrome", with:

- **Save to preset**, or, when another preset was chosen in the game, **Use
  Warm** or **Use and save Warm** (it becomes the game's preset);
- **Save as new preset**: a copy named "… (in game)", assigned to the game. It
  is the only choice when effects were tried in a game without a preset;
- **Discard**: the game goes back to the configuration Basalto wrote.

Basalto refuses to launch the game again while such changes are neither saved
nor discarded. The Launch tab says "Press End in the game for the Basalto
overlay: …" when the backend the plan resolves to has an overlay.

## How it talks to Basalto

Both directions use plain files next to the game's configuration,
`generated/vkbasalt/<game id>/vkBasalt.conf` in the data directory. The layer
never reads Basalto's catalog, and the interface never sees these files.

1. **The preset.** The vkBasalt adapter writes `overlay = True`,
   `overlayKey = End`, `basaltoPreset = "<name>"` and
   `basaltoEffects = <alias>:<alias>…` (the preset's effects in order, disabled
   ones too, so they can be turned on). Each listed effect gets `<alias>.label`,
   `<alias>.includePath` and `.texturePath` when it needs one, and for included
   effects with controls `<alias>.params` plus `<key>`, `<key>.label`, `.min`,
   `.max` and `.step`.
2. **The menu.** `basaltoPresetId` (absent when the game has no preset) and
   `basaltoPresets = preset_<id>:…`, each with `.label`, `.id` and `.file`:
   every catalog preset the adapter can write a configuration for, and the
   applied one as applied, unsaved edits included. Each other preset is written
   as a complete configuration in `presets/<id>.conf` beside the main file.
   `basaltoLibrary = shader_<id>:…` lists the shaders that are not hidden and
   that the panel can add: ReShade FX with at most one include folder and one
   texture folder, sorted by name, at their defaults.
3. **The changes.** After each change the layer writes `vkBasalt.conf.overlay`
   (a temporary file, then a rename): `preset = <id>`, `basaltoEffects` (the
   list in order), `effects` (the enabled ones) and one `<key> = <value>` line
   per value. The layer never writes a configuration file.
4. **Import.** When asked, the adapter reads the state file, only if it is a
   regular file of at most 64 KiB (a symbolic link is refused). It takes the
   preset shown, the effects in the panel's order (library additions come in at
   their defaults) and the values within each control's range. The service adds
   one summary line per change ("Preset A → B", "Added X", "Removed X", "X on",
   "Label a → b"). Saving goes through the normal catalog validation.
5. **Basalto's configuration wins.** Any configuration Basalto writes for the
   game (a launch, a saved or unsaved preset edit, a preset change) replaces the
   panel's state in the running game, and Basalto deletes the state file at the
   same time. Unsaved in-game changes are therefore lost when you edit the preset
   in Basalto while the game runs.

## In the layer

The overlay is part of
[`overlay.patch`](../third-party/vkbasalt/overlay.patch); the panel uses Dear
ImGui v1.91.9b, vendored unmodified. Like MangoHud, the layer draws the panel in
its present hook after the effects and reads the keyboard without a preloaded
library.

- **Drawing.** While the panel is visible, each present submits the effects and
  then the panel. While it is hidden, the only cost is one key-state query per
  frame.
- **Input.** On X11 and XWayland, one `XQueryKeymap` per frame on the layer's
  own connection. On native Wayland, a hook on `vkCreateWaylandSurfaceKHR` takes
  the game's display connection; the layer binds its own keyboard on a private
  queue and maps keys with xkbcommon.
- **Applying.** A change rebuilds the effect chain through the live-reload path
  ([LIVE_PARAMETERS.md](LIVE_PARAMETERS.md)), 150 ms after the last key and
  never while Left or Right is held. Switching preset loads that preset's file
  in memory; the watched file stays the main configuration.
- **Compile check.** Before an effect is turned on, added or enabled by a preset
  switch, the layer compiles it and checks that its include and texture folders
  match the others' (the configuration has one of each). On failure nothing
  changes and the panel shows a red line, such as "… couldn't compile (see log)".
- **Assertions.** Dear ImGui assertions are logged and never stop the game.

## Limits

- **The game also receives the keys.** End, the arrows, Space and Delete act in
  the game too. The key is fixed to End.
- **Keyboard only.** Values exist only for included effects with controls;
  other effects can be turned on and off. Effects cannot be reordered in the
  game. LUTs, GLSL shaders and shaders that need several include or texture
  folders are not offered.
- **Switching preset drops** the unsaved changes to the preset you leave.
- **Compiling costs time.** The check compiles an effect once more, in the
  present path: a few milliseconds for the included effects, a longer stutter
  for large shaders. A shader that failed stays refused until the game restarts.
- **Files.** Each launch and live update rewrites one file per offered preset
  (`presets/<id>.conf`, listed in the launch plan). Files of deleted presets
  stay.
- **Host libraries.** The build needs `libwayland-client` and `libxkbcommon`;
  without them it is not enabled.
- **Text.** Labels use the Latin-1 glyph range; other characters show as `?`.
- **Not tried:** drawing the panel on a hardware driver (it has been drawn with
  Mesa's software driver), native Wayland keys on a real compositor (they have
  been read from a test compositor), sRGB and HDR swapchains, games with several
  swapchains (the panel draws on the first), and resizing while the panel shows.

## End-to-end check

[`overlay_smoke`](../crates/basalto-core/examples/overlay_smoke.rs) launches
`vkcube` with a three-effect preset (Exposure, Monochrome turned off, Vignette)
and a second preset, Warm (Sepia). It waits for key presses, imports and saves
the in-game changes twice, the second time requiring a switch to Warm, and
finally turns the effects off. It creates `ready`, `saved`,
`switched` and `off` in the given directory and waits for `keys-done` and
`keys2-done`. On a private display, with `xdotool`:

```sh
signals=$(mktemp -d)
Xvfb :96 -screen 0 1280x720x24 -nolisten tcp &
env WAYLAND_DISPLAY=basalto-private-no-wayland DISPLAY=:96 \
  cargo run --locked --offline -p basalto-core --example overlay_smoke -- "$signals" &
# when $signals/ready exists: show the panel, raise Exposure, turn Monochrome on
DISPLAY=:96 xdotool key End Down Right Right Right Down space
touch "$signals/keys-done"
# when $signals/saved exists: preset row, next preset, Add row, add
DISPLAY=:96 xdotool key Up Up Up Up Up Up Up Up Right
sleep 1
DISPLAY=:96 xdotool key Down Down Down Down Down Down Down Down Right space
touch "$signals/keys2-done"
```

vkcube itself pauses on Space. Moving the X keyboard focus away from its window
first keeps vkcube from reacting, while the layer, which reads the key state,
still sees the keys. To keep frames, add Mesa's screenshot layer as in
[LIVE_PARAMETERS.md](LIVE_PARAMETERS.md#end-to-end-check).
