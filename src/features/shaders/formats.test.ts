import { describe, expect, it } from "vitest";

import { formatForPath, SHADER_EXTENSIONS } from "./formats";

describe("shader formats", () => {
  it("offers every known extension in the import dialog", () => {
    expect(SHADER_EXTENSIONS).toEqual(["fx", "glsl", "frag", "cube", "png"]);
  });

  it("names the format of a picked file by its extension, whatever its case", () => {
    expect(formatForPath("/shaders/Effect.fx")).toBe("reshadeFx");
    expect(formatForPath("/shaders/effect.GLSL")).toBe("glslFragment");
    expect(formatForPath("/shaders/effect.frag")).toBe("glslFragment");
    expect(formatForPath("/luts/Film.cube")).toBe("lutCube");
    expect(formatForPath("/luts/film.v2.png")).toBe("lutPng");
  });

  it("leaves the format alone for an extension it does not know", () => {
    expect(formatForPath("/shaders/readme.txt")).toBeNull();
    expect(formatForPath("/shaders/effect")).toBeNull();
  });
});
