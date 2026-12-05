# Included content

Basalto includes 23 original effects and 7 preset templates, so a first visible
result needs no shader download, dependency or parameter name. They are compiled
into the application and written to its data directory on first start. All are
standalone ReShade FX files: one technique, one pass, color buffer only, with no
includes, textures or depth access.

## Effects

| Effect | What it does | Controls: default (range) |
|---|---|---|
| Gentle sharpen | Four-neighbor sharpening | Fixed strength 0.7 |
| Gentle contrast | Separates light and dark around the midtones | Fixed contrast 1.08 |
| Rich color | Raises saturation | Fixed saturation 1.25 |
| Monochrome | Luminance-weighted grayscale | None |
| Exposure | Brightens or darkens in stops | Exposure (stops) 0.25 (−2 to 2) |
| Gamma | Lifts or lowers midtones, endpoints fixed | Gamma 1.1 (0.5 to 2.5) |
| Levels | Sets the black and white points | Black point 0.03 (0 to 0.4), White point 0.97 (0.6 to 1) |
| Curves | Blends in an S-curve for contrast | Contrast 0.3 (0 to 1) |
| Vibrance | Boosts muted colors more than saturated ones | Vibrance 0.6 (−1 to 1) |
| White balance | Warm/cool and green/magenta shift | Warmth 0.35, Tint 0 (both −1 to 1) |
| Sepia | Blends in a warm monochrome | Mix 0.65 (0 to 1) |
| Vignette | Darkens the edges, elliptical falloff | Darkening 0.5 (0 to 1), Clear center 0.3 (0 to 0.9) |
| Fine grain | Fine animated monochrome grain | Grain 0.08 (0 to 0.2) |
| Chromatic aberration | Separates red and blue toward the edges | Separation (pixels) 2 (0 to 8) |
| Posterize | Reduces the image to color bands | Color levels 8 (2 to 32) |
| Scanlines | Simple horizontal scanlines, not a CRT simulation | Darkening 0.35 (0 to 0.8), Spacing (pixels) 3 (2 to 8) |
| Sharpen | Adjustable four-neighbor edge detail | Sharpening 0.8 (0 to 1) |
| Protanopia, Deuteranopia, Tritanopia assist | Moves color differences a color-blind viewer cannot see into channels they can | Strength 1 (0 to 2) |
| Protanopia, Deuteranopia, Tritanopia simulation | Shows roughly how a person without red, green or blue cones sees the image | Mix 1 (0 to 1) |

The exact steps, labels and hashes are in
[`manifest.json`](../crates/basalto-core/assets/starter/v3/manifest.json).

### Color-vision effects

- **Simulation** uses the severity-1.0 matrices of Machado, Oliveira and
  Fernandes, "A Physiologically-based Model for Simulation of Color Vision
  Deficiency" (IEEE TVCG 15(6), 2009), in linear RGB (sRGB approximated by gamma
  2.2). **Mix** blends with the original; it is not a severity scale.
- **Assist** is daltonization: the difference between the image and its
  simulation is added back through a matrix that moves it into channels the
  viewer still separates. Protanopia and deuteranopia use the matrix
  `[0 0 0; 0.7 1 0; 0.7 0 1]` from Fidaner, Lin and Ozguven, "Analysis of Color
  Blindness" (Stanford PSYCH 221 project, 2005), where it is applied to
  protanopia. Using it for deuteranopia, and the tritanopia matrix (the blue
  difference, weighted 0.7, into red and green), are Basalto's choices.
  **Strength** below 1 suits milder color weakness.
- The shaders follow these published algorithms. They have not been evaluated
  with color-blind users and are not a validated accessibility aid.

## Preset templates

| Template | Id | Effects, in order |
|---|---|---|
| Natural | `natural` | Gentle contrast → Rich color |
| Crisp | `crisp` | Gentle sharpen → Gentle contrast → Rich color |
| Monochrome | `monochrome` | Monochrome |
| Balanced | `balanced` | Curves → Vibrance → Sharpen |
| Warm film | `warm-film` | White balance → Fine grain → Vignette |
| Retro | `retro` | Posterize → Scanlines |
| Color vision check | `color-vision-check` | Deuteranopia assist → Deuteranopia simulation |

Templates use each effect's defaults. Color vision check shows which differences
the assist restores; it is for demonstration, not for play. The id is what
`npm run test:native -- --starter-preset=<id>` takes.

## Using them

- **Shaders** always lists the included effects: the desktop app registers any
  that are missing each time it starts. They cannot be edited or deleted.
  **⋯ → Hide** leaves one out of the Shaders list and the preset editor's picker;
  presets that use it keep working. **Show hidden (n)** at the end of the list
  reveals hidden effects, and **⋯ → Show** brings one back.
- **Presets → Included → Use** makes an editable copy of a template and opens it
  in the editor. Using the same template again makes another copy, for example
  `Natural (2)`.
- **Preview** runs templates directly, without making a copy.
- In the preset editor, the selected effect shows its controls as sliders with
  **Reset to defaults**. The first four effects in the table show **Fixed
  strength** instead. An imported shader shows a **Parameters** text field;
  an override there blocks the launch (see [Controls](#controls)).
- **About → Included collection** shows the revision, the license statement of
  the collection and the **SHA-256 identities** of the files. **Verify included
  effects** checks the files and restores missing files and registrations; it
  creates no preset.

## Controls

Only the controls in the table can be set, and only within their ranges. Rust
checks each value against the manifest before it writes a configuration, and
only while the effect's file is byte-identical to the included one. A changed
file blocks the preset with a message that the content was modified.

- **vkBasalt** writes the values into the game's configuration. With the
  included vkBasalt build, a change reaches a running game
  ([LIVE_PARAMETERS.md](LIVE_PARAMETERS.md)).
- **Gamescope** takes no values: a preset can use one included effect at its
  defaults ([BACKENDS.md](BACKENDS.md#gamescope)).
- **Imported shaders** take no values: an override on one blocks the preset
  instead of being ignored.

## Install and update

- The files live in `library/basalto-starter/3/` under the application data
  directory ([SAFETY.md](SAFETY.md)), with `manifest.json` and `PROVENANCE.md`.
  Each effect has a fixed identifier, so presets and saved values stay valid.
- At start, and on **Verify included effects**, Basalto compares every file with
  the bytes compiled into the application. A missing file is written again. A
  file that differs is kept, never overwritten, and stops the whole pass, so
  nothing else is restored until it is dealt with. The message names the file:
  move or delete it, then choose **Verify included effects**.
- A new revision may change an effect's code only when its identifier, control
  keys and ranges stay the same. A registration that points at the exact file
  of an earlier revision moves to the current one. Files of earlier revisions
  (`library/basalto-starter/1/`, `2/`) are left in place and never deleted.

## Provenance and licensing

The effects are original Basalto code; no SweetFX or ReShade shader code,
include or texture is copied. Their sources, hashes and the changes per revision
are in [`PROVENANCE.md`](../crates/basalto-core/assets/starter/v3/PROVENANCE.md)
beside the manifest. Licensing: [LICENSING.md](LICENSING.md).

## Reference runs

Each included effect lists its reference runs in a game's Launch tab. They are
vkBasalt runs on Mesa's software driver; [COMMON_EFFECTS.md](COMMON_EFFECTS.md)
says what they cover.

## Developer checks

With Xvfb, ImageMagick's `import` and a Vulkan driver installed, these run every
included effect through the preview service on private displays, in temporary
data, and write `qualification.json`:

```sh
cargo run --locked --offline -p basalto-core --example common_effects_smoke -- defaults
cargo run --locked --offline -p basalto-core --example common_effects_smoke -- bounds
```

`defaults` runs each effect at its defaults; `bounds` runs each effect with
controls at all-minimum and all-maximum. A template in an isolated catalog:
`npm run test:native -- --headless --capture --managed-backend --starter-preset=<id>`
([RUNNING.md](RUNNING.md#vkbasalt-smoke-check)).
