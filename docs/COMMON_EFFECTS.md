# Reference runs of the included effects

A game's **Launch** tab lists the reference runs of the included effects in its
preset under **Launch details → Reference runs**. Each ends with "Record:
docs/COMMON_EFFECTS.md#native-qualification", which is the section below.

## Native qualification

Every reference run used vkBasalt; no included effect has one for Gamescope.
Each rendered the effect through Basalto's preview service (captured frames,
bundled vkmark texture scene) on a private X display with Mesa's software Vulkan
driver (llvmpipe), on Linux x86-64 with glibc. A run passed when both panes had
three captured frames, the applied pane only after vkBasalt logged the effect's
creation and draw commands with no error. All 23 effects ran at their defaults
with the included build `0.3.2.10-basalto-2`; Exposure, Gamma, Levels, Curves
and Sepia also ran with `0.3.2.10-basalto-no-fxaa-1` at every control's minimum
and maximum. Both are earlier revisions of the included build. A reference run
shows that the effect compiles and draws, not how it looks in your game, on your
driver or with other values. The effects: [INCLUDED_CONTENT.md](INCLUDED_CONTENT.md).
