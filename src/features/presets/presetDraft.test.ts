import { describe, expect, it } from "vitest";

import * as fixture from "../../test/fixtures";
import { starterPack } from "../library/starterContent";
import { draftFor, emptyDraft, presetFromDraft, summary } from "./presetDraft";

const exposure = starterPack.effects.find((effect) => effect.name === "Exposure")!;
const levels = starterPack.effects.find((effect) => effect.name === "Levels")!;
const sharpen = starterPack.effects.find((effect) => effect.name === "Gentle sharpen")!;
const effect = (shaderId: string, parameters = {}, enabled = true) => ({ shaderId, enabled, parameters });

describe("preset drafts", () => {
  it("starts a new preset empty and unsaved", () => {
    expect(emptyDraft()).toEqual({ id: null, name: "", effects: [], parameterDrafts: {}, selected: null });
  });

  it("opens a saved preset as a copy, with its parameters as text and its first effect selected", () => {
    const preset = fixture.preset({ effects: [effect("shader", { strength: 0.75, mode: "cinema" }), effect("other")] });
    const draft = draftFor(preset);
    expect(draft).toMatchObject({ id: "preset", name: "Look", selected: "shader" });
    expect(draft.parameterDrafts).toEqual({ shader: 'strength=0.75\nmode="cinema"', other: "" });
    expect(draft.effects).toEqual(preset.effects);
    draft.effects[0]!.enabled = false;
    expect(preset.effects[0]!.enabled).toBe(true);
    expect(draftFor(fixture.preset({ effects: [] })).selected).toBeNull();
  });

  it("reads an imported shader's parameters from its text and trims the name", () => {
    const draft = { ...draftFor(fixture.preset()), name: "  Renamed  ", parameterDrafts: { shader: "strength=0.5\nenabled=true" } };
    expect(presetFromDraft(draft, "new-id")).toEqual({
      id: "new-id", name: "Renamed", effects: [effect("shader", { strength: 0.5, enabled: true })],
    });
    expect(presetFromDraft({ ...draft, parameterDrafts: {} }, "new-id").effects[0]!.parameters).toEqual({});
  });

  it("keeps an included effect's slider values and ignores text left for it", () => {
    const draft = draftFor(fixture.preset({ effects: [effect(exposure.id, { BasaltoExposureStops: -1.5 })] }));
    const preset = presetFromDraft({ ...draft, parameterDrafts: { [exposure.id]: "not a parameter line" } }, "preset");
    expect(preset.effects[0]!.parameters).toEqual({ BasaltoExposureStops: -1.5 });
  });

  it("refuses text that does not parse, so a broken draft is neither saved nor sent live", () => {
    const draft = { ...draftFor(fixture.preset()), parameterDrafts: { shader: "strength" } };
    expect(() => presetFromDraft(draft, "preset")).toThrow("Parameter line 1 must use name=value.");
  });
});

describe("effect summary", () => {
  it("says off for a disabled effect, whatever its values", () => {
    expect(summary(effect(exposure.id, { BasaltoExposureStops: 1 }, false))).toBe("off");
  });

  it("tells an imported shader's own parameters from its defaults", () => {
    expect(summary(effect("shader"), "strength=0.5")).toBe("custom parameters");
    expect(summary(effect("shader"), "  \n")).toBe("shader defaults");
    expect(summary(effect("shader"))).toBe("shader defaults");
  });

  it("lists an included effect's values by label, without the unit, falling back to the defaults", () => {
    expect(summary(effect(exposure.id, { BasaltoExposureStops: -1.5 }))).toBe("exposure -1.5");
    expect(summary(effect(levels.id, { BasaltoLevelsBlack: 0.1, BasaltoLevelsWhite: "" }))).toBe("black point 0.1 · white point 0.97");
    expect(summary(effect(sharpen.id))).toBe("fixed strength");
  });
});
