import { describe, expect, it } from "vitest";

import { formatParameterText, parseParameterText } from "./parameters";

describe("preset parameter text", () => {
  it("parses numbers, booleans, and strings", () => {
    expect(parseParameterText('strength=0.75\nenabled=true\nlabel="true"\nmode=cinema')).toEqual({
      strength: 0.75,
      enabled: true,
      label: "true",
      mode: "cinema",
    });
  });

  it("round-trips values without changing string types", () => {
    const values = { strength: 1, enabled: false, numericLabel: "1", empty: "" };
    expect(parseParameterText(formatParameterText(values))).toEqual(values);
  });

  it("rejects malformed and duplicate lines", () => {
    expect(() => parseParameterText("strength")).toThrow(/name=value/i);
    expect(() => parseParameterText("strength=1\nstrength=2")).toThrow(/more than once/i);
    expect(() => parseParameterText('label="unterminated')).toThrow(/quoted string/i);
  });
});
