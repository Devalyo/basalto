# Basalto included effects — revision 3

Original project sources. The four starter effects were created on October 8,
2026 and the thirteen Common Effects on October 16, 2026; revision 3 (October 27,
2026) retunes ten of them and adds six color-vision effects (October 28).
They implement elementary color transforms and sampling operations; no
SweetFX/ReShade shader code, includes or textures are copied. Every effect is
standalone, color-buffer only and single-technique, single-pass. Adjustable
uniforms are uniquely named scalar floats; Fine grain also reads ReShade's
standard `source = "framecount"` value to animate. See manifest.json for exact
hashes, labels, ranges and defaults. Public distribution licensing remains the
Basalto owner's decision.

Why revision 3: in a measured game frame (vkQuake), most defaults changed the
image too little to notice. Retuned, same identities, control keys and ranges:

- Gentle sharpen: fixed strength 0.35 → 0.7. Sharpen: default 0.35 → 0.8.
- Rich color: fixed saturation 1.12 → 1.25. Vibrance: default 0.35 → 0.6.
- White balance: warmth default 0.10 → 0.35.
- Vignette: darkening 0.4 → 0.5, clear center 0.35 → 0.3.
- Fine grain: default 0.04 → 0.08, now animated per frame.
- Chromatic aberration: the shift now equals the set pixels at the screen edge
  (it was half of that).
- Posterize: 6 → 8 levels. Scanlines: darkening 0.2 → 0.35.

The other seven effects are byte-identical to their earlier revisions.

Color-vision effects (added October 28, 2026; original code from published
algorithms, no third-party shader source):

- Protanopia, deuteranopia and tritanopia simulation use the severity-1.0
  matrices of G. M. Machado, M. M. Oliveira and L. A. F. Fernandes, "A
  Physiologically-based Model for Simulation of Color Vision Deficiency", IEEE
  Transactions on Visualization and Computer Graphics 15(6), 2009, applied in
  linear RGB (sRGB approximated by gamma 2.2). "Mix" is a blend with the
  original, not the paper's severity model.
- The assist effects use daltonization: the difference between the image and its
  simulation is redistributed with the protan/deutan error-modification matrix of
  O. Fidaner, P. Lin and N. Ozguven, "Analysis of Color Blindness" (Stanford
  Psych 221 project, 2005). The tritan redistribution is a Basalto choice by
  analogy, not taken from that source.
- These follow published algorithms and were checked against a reference
  implementation and a synthetic test plate; they have not been evaluated with
  colour-blind users and are not a validated accessibility aid.

Lifecycle rule: a revision may retune an effect in place only when its identity,
control keys and ranges stay the same, so presets and saved values remain valid.
Files of earlier revisions are never overwritten or deleted; registrations that
exactly match an earlier revision move to this one. See docs/INCLUDED_CONTENT.md
and docs/COMMON_EFFECTS.md in the project for qualification records and limits.
Proton output is unqualified.
