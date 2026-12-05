import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import type { Catalog } from "../../types/domain";
import * as fixture from "../../test/fixtures";
import { SetupStrip, setupSteps } from "./SetupStrip";

const empty = fixture.emptyCatalog();
const backend = (available: boolean) => fixture.backend({ availability: available ? { status: "available" } : { status: "unavailable", reason: "missing" } });
const withGame = (assignedPresetId: string | null): Catalog => ({
  ...empty,
  presets: [fixture.preset({ effects: [] })],
  games: [fixture.game({ name: "Demo", assignedPresetId })],
});
const done = (catalog: Catalog, available: boolean) => setupSteps(catalog, [backend(available)]).map((step) => step.done);

describe("first-run setup strip", () => {
  it("tracks backend, preset, game and assignment independently", () => {
    expect(done(empty, false)).toEqual([false, false, false, false]);
    expect(done(empty, true)).toEqual([true, false, false, false]);
    expect(done(withGame(null), false)).toEqual([false, true, true, false]);
    expect(done(withGame("preset"), true)).toEqual([true, true, true, true]);
  });
  it("does not count an assignment to a deleted preset", () => {
    expect(done({ ...withGame("removed") }, true)[3]).toBe(false);
  });
  it("offers each open step as one action and marks finished ones without a button", () => {
    const html = renderToStaticMarkup(<SetupStrip steps={setupSteps(withGame(null), [backend(true)])} onStep={() => {}} />);
    expect(html.match(/<button/g)).toHaveLength(1);
    expect(html).toContain("Assign a preset");
    expect(html.match(/Done/g)).toHaveLength(3);
  });
});
