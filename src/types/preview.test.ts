import { describe, expect, it } from "vitest";

import { parsePresetKey, presetKey } from "./preview";

describe("preview preset keys", () => {
  it("writes a preset as kind and id, and reads it back", () => {
    expect(presetKey({ kind: "saved", id: "8c851d86" })).toBe("saved:8c851d86");
    expect(presetKey({ kind: "starter", id: "warm-film" })).toBe("starter:warm-film");
    for (const preset of [{ kind: "saved", id: "a:b" }, { kind: "starter", id: "monochrome" }] as const) {
      expect(parsePresetKey(presetKey(preset))).toEqual(preset);
    }
  });

  it("splits at the first colon and takes a key that is not marked as saved for an included preset", () => {
    expect(parsePresetKey("saved:one:two")).toEqual({ kind: "saved", id: "one:two" });
    expect(parsePresetKey("monochrome")).toEqual({ kind: "starter", id: "monochrome" });
  });
});
