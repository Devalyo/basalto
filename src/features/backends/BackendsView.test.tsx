import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";
import { basalto } from "../../services/basalto";
import type { BackendDescriptor } from "../../types/domain";
import * as fixture from "../../test/fixtures";
import { BackendCard, BackendsView } from "./BackendsView";

const backend = (id: string, name: string, role: BackendDescriptor["role"], available: boolean) => {
  const base = fixture.backend();
  return fixture.backend({
    id, name, role, detectedPath: available ? `/detected/${id}` : null,
    capabilities: { ...base.capabilities, maxEffects: role === "experimental" ? 1 : null, externalTextures: true },
    availability: available ? { status: "available" } : { status: "unavailable", reason: `${name} was not found.` },
  });
};
afterEach(() => vi.restoreAllMocks());

describe("backends as peers", () => {
  it("shows every backend with availability, capabilities and formats without disclosures", () => {
    vi.spyOn(basalto, "isDesktop").mockReturnValue(false);
    const html = renderToStaticMarkup(<BackendsView onRefresh={() => {}} backends={[
      backend("vkbasalt", "vkBasalt", "primary", true),
      backend("gamescope", "Gamescope", "primary", false),
      backend("future", "Future backend", "experimental", true),
    ]} />);
    for (const text of ["vkBasalt", "Gamescope", "Primary", "Experimental", "Gamescope was not found.", "/detected/vkbasalt", "Effect ordering", "Up to 1", "Refresh detection", "ReShade FX"]) {
      expect(html).toContain(text);
    }
    expect(html).not.toContain("<details");
    expect(html).not.toMatch(/class="[^"]*\bbg-ember\b/); // no primary (ember) action
  });

  it("tells running-game updates apart from runtime shader controls", () => {
    const row = (html: string, label: string) => html.slice(html.indexOf(label), html.indexOf("</dd>", html.indexOf(label)));
    const live = renderToStaticMarkup(<BackendCard backend={fixture.backend({ liveUpdates: true })} />);
    expect(row(live, "Updates a running game")).toContain("Yes");
    expect(row(live, "Runtime shader controls")).toContain("No");
    const next = renderToStaticMarkup(<BackendCard backend={fixture.backend({ liveUpdates: false })} />);
    expect(row(next, "Updates a running game")).toContain("No");
  });

  it("shows the included build in the card of the backend that reports one, whatever its id", () => {
    vi.spyOn(basalto, "isDesktop").mockReturnValue(false);
    const panel = 'aria-label="Included vkBasalt build"';
    const cardOf = (html: string, id: string) => {
      const start = html.lastIndexOf("<section", html.indexOf(`aria-labelledby="backend-${id}"`));
      return html.slice(start, html.indexOf(`aria-label="`, html.indexOf("<dl", start)));
    };
    const html = renderToStaticMarkup(<BackendsView onRefresh={() => {}} backends={[
      fixture.backend({ id: "gamescope", name: "Gamescope" }),
      fixture.backend({ id: "other", name: "Other backend", managedBuild: true }),
    ]} />);
    expect(html.split(panel)).toHaveLength(2);
    expect(cardOf(html, "other")).toContain(panel);
    expect(cardOf(html, "gamescope")).not.toContain(panel);

    // No listed backend reports one (browser mode lists none): the panel stands alone.
    const alone = renderToStaticMarkup(<BackendsView onRefresh={() => {}} backends={[fixture.backend({ id: "gamescope", name: "Gamescope" })]} />);
    expect(alone.split(panel)).toHaveLength(2);
    expect(alone.indexOf(panel)).toBeLessThan(alone.indexOf('aria-labelledby="backend-gamescope"'));
  });

  it("renders a backend it has never seen from its descriptor alone", () => {
    vi.spyOn(basalto, "isDesktop").mockReturnValue(false);
    // The descriptor the core lists for the third adapter in crates/basalto-core/tests/backend_extension.rs.
    const demo: BackendDescriptor = {
      id: "demo-env", name: "Demo (environment variable)", role: "experimental", detectedPath: null, liveUpdates: false, inGameOverlay: null, managedBuild: false,
      capabilities: {
        shaderFormats: ["reshadeFx"], maxEffects: 1, externalTextures: false, depthBuffer: false,
        runtimeParameters: false, curatedParameters: false, effectOrdering: false,
      },
      availability: { status: "available" },
    };
    const html = renderToStaticMarkup(<BackendsView onRefresh={() => {}} backends={[
      fixture.backend(), fixture.backend({ id: "gamescope", name: "Gamescope" }), demo,
    ]} />);
    expect(html.match(/<section[^>]*aria-labelledby="backend-/g)).toHaveLength(3);
    // Only its own card: the other cards show the same labels and values.
    const start = html.lastIndexOf("<section", html.indexOf('aria-labelledby="backend-demo-env"'));
    const card = html.slice(start, html.indexOf("</section>", start));
    for (const text of [">Demo (environment variable)</h2>", ">Experimental<", ">Available<", "Up to 1", "ReShade FX"]) {
      expect(card).toContain(text);
    }
    const rows = [...card.matchAll(/<dt>([^<]+)<\/dt><dd[^>]*>(?:<span[^>]*>)?([^<]+)/g)].map((row) => `${row[1]}: ${row[2]}`);
    expect(rows).toEqual([
      "Effects: Up to 1", "Effect ordering: No", "External textures: No", "Depth buffer: No",
      "Included effect controls: No", "Updates a running game: No", "Runtime shader controls: No",
    ]);
    expect(card).not.toContain("vkBasalt");
  });
});
