import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { starterPack } from "../library/starterContent";
import { EffectControls } from "./EffectControls";

describe("included effect controls", () => {
  const definitions = starterPack.effects.find(effect => effect.name === "Exposure")!.parameters;
  it("renders labeled, bounded slider and value inputs with live-update guidance", () => {
    const html = renderToStaticMarkup(<EffectControls definitions={definitions} values={{}} disabled={false} onChange={() => {}} />);
    expect(html).toContain("Exposure (stops)");
    expect(html.match(/min="-2"/g)).toHaveLength(2);
    expect(html.match(/max="2"/g)).toHaveLength(2);
    expect(html).toContain('type="range"');
    expect(html).toContain('value="0.25"');
    expect(html).toContain("Live with included vkBasalt");
    expect(html).toContain("adding, removing or disabling effects apply on next launch");
    expect(html).not.toContain("textarea");
  });
  it("retains custom values and flags unexpected keys rather than hiding them", () => {
    const html = renderToStaticMarkup(<EffectControls definitions={definitions} values={{ BasaltoExposureStops: -1.5, unknown: 1 }} disabled={false} onChange={() => {}} />);
    expect(html).toContain('value="-1.5"');
    expect(html).toContain("Unrecognized settings: unknown");
    expect(html).toContain("Reset to defaults");
  });
  it("disables controls for an inactive effect without discarding its values", () => {
    const html = renderToStaticMarkup(<EffectControls definitions={definitions} values={{ BasaltoExposureStops: 1 }} disabled onChange={() => {}} />);
    expect(html.match(/disabled=""/g)).toHaveLength(3);
    expect(html).toContain('value="1"');
  });
});
