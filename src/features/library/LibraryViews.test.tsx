// @vitest-environment jsdom
import { act } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { basalto } from "../../services/basalto";
import type { Catalog } from "../../types/domain";
import * as fixture from "../../test/fixtures";
import { cleanup, getByRole, isHidden, parse, queryAllByRole, queryByRole, render } from "../../test/dom";
import { AboutView } from "../about/AboutView";
import { GamesView } from "../games/GamesView";
import { PresetsView } from "../presets/PresetsView";
import { ShadersView } from "../shaders/ShadersView";
import { starterEffect, starterPack } from "./starterContent";

const empty = fixture.emptyCatalog();
const populated: Catalog = fixture.catalog({
  games: [fixture.game({ name: "Demo game", launchTarget: { kind: "command", program: "/games/demo", arguments: [], workingDirectory: null } })],
  shaders: [fixture.shader({ name: "My effect", sourcePath: "/shaders/effect.fx" })],
  presets: [fixture.preset({ name: "My look" })],
});
const allIncluded: Catalog = { ...empty, shaders: starterPack.effects.map(effect => fixture.shader({ id: effect.id, name: effect.name, sourcePath: `/managed/${effect.id}.fx` })) };
const mutate = async () => true;
const page = (view: React.ReactElement) => parse(renderToStaticMarkup(view));
/** A Delete action that exists but stays hidden until its ⋯ menu opens. */
function expectDeleteInClosedMenu(container: HTMLElement, name: string) {
  expect(getByRole(container, "button", `More actions for ${name}`).getAttribute("aria-expanded")).toBe("false");
  const remove = container.querySelector(`[aria-label="Delete ${name}"]`)!;
  expect(remove.textContent).toBe("Delete");
  expect(isHidden(remove)).toBe(true);
}
beforeEach(() => { vi.spyOn(basalto, "isDesktop").mockReturnValue(true); });
afterEach(() => vi.restoreAllMocks());

describe("library-first views", () => {
  it("starts without editors and keeps one explicit create action", () => {
    const views = [
      [<GamesView catalog={empty} backends={[]} mutate={mutate} onNavigate={() => {}} />, "Add game"],
      [<ShadersView catalog={empty} mutate={mutate} />, "Import shader"],
      [<PresetsView catalog={empty} mutate={mutate} />, "Create preset"],
    ] as const;
    for (const [view, action] of views) {
      const html = page(view);
      expect(getByRole(html, "button", action).classList).toContain("bg-ember"); // the primary action
      expect(html.querySelector("form, input, textarea")).toBeNull();
      expect(html.querySelectorAll(".bg-ember")).toHaveLength(1);
    }
  });

  it("shows each game's preset and one launch entry, with editing and removal kept in the drawer", () => {
    const html = page(<GamesView catalog={populated} backends={[]} mutate={mutate} onNavigate={() => {}} />);
    expect(html.textContent).toContain("My look");
    expect(getByRole(html, "button", "Review launch for Demo game")).toBeDefined();
    expect(html.querySelector('[aria-label="Delete Demo game"]')).toBeNull();
    expect(html.textContent).not.toContain("/games/demo");
  });

  it("flags a missing preset and disables launch for unassigned games", () => {
    const html = page(<GamesView mutate={mutate} backends={[]} onNavigate={() => {}}
      catalog={{ ...populated, games: [{ ...populated.games[0]!, assignedPresetId: "gone" }, { ...populated.games[0]!, id: "other", name: "Other", assignedPresetId: null }] }} />);
    expect(html.textContent).toContain("Missing preset");
    expect(html.textContent).toContain("No preset");
    expect(getByRole<HTMLButtonElement>(html, "button", "Review launch for Other").disabled).toBe(true);
  });

  it("keeps edit and preview on preset tiles with deletion in a menu", () => {
    const html = page(<PresetsView catalog={populated} mutate={mutate} onPreview={() => {}} />);
    expect(getByRole(getByRole(html, "region", "Yours"), "button", "Preview My look").textContent).toBe("Preview");
    expect(getByRole(html, "button", "Edit My look").textContent).toBe("Edit");
    expectDeleteInClosedMenu(html, "My look");
  });

  it("lists every included preset as an editable copy action", () => {
    const html = page(<PresetsView catalog={empty} mutate={mutate} />);
    for (const template of starterPack.presets) {
      expect(getByRole<HTMLButtonElement>(html, "button", `Use ${template.name}`).disabled).toBe(false);
    }
    expect(html.textContent).toContain("editable copy");
  });

  it("keeps included presets read-only in browser mode", () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(false);
    const html = page(<PresetsView catalog={empty} mutate={mutate} />);
    const use = queryAllByRole(html, "button", /^Use /) as HTMLButtonElement[];
    expect(use).toHaveLength(starterPack.presets.length);
    expect(use.every(button => button.disabled)).toBe(true);
    expect(html.textContent).toContain("Open the desktop app");
  });

  it("puts shader paths inline and edit/remove in a menu", () => {
    const html = page(<ShadersView catalog={populated} mutate={mutate} />);
    expect(html.textContent).toContain("/shaders/effect.fx");
    expect(html.textContent).toContain("ReShade FX");
    const edit = html.querySelector('[aria-label="Edit My effect"]')!;
    expect(edit.textContent).toBe("Edit");
    expect(isHidden(edit)).toBe(true);
    expectDeleteInClosedMenu(html, "My effect");
  });

  it("offers Hide instead of editing or deleting included shaders", () => {
    const effect = starterPack.effects[0]!;
    const html = page(<ShadersView catalog={{ ...empty, shaders: [allIncluded.shaders[0]!] }} mutate={mutate} />);
    expect(html.querySelector(`[aria-label="Edit ${effect.name}"]`)).toBeNull();
    expect(html.querySelector(`[aria-label="Delete ${effect.name}"]`)).toBeNull();
    expect(isHidden(html.querySelector(`[aria-label="Hide ${effect.name}"]`)!)).toBe(true);
    expect(html.textContent).toContain("Included");
    expect(html.textContent).toContain(effect.description);
  });

  it("leaves hidden shaders out of the list behind one toggle", () => {
    const [first, second] = allIncluded.shaders;
    const html = page(<ShadersView catalog={{ ...allIncluded, hiddenShaderIds: [first!.id] }} mutate={mutate} />);
    expect(html.textContent).not.toContain(first!.name);
    expect(html.textContent).toContain(second!.name);
    expect(getByRole(html, "button", "Show hidden (1)")).toBeDefined();
    expect(queryByRole(page(<ShadersView catalog={allIncluded} mutate={mutate} />), "button", /Show hidden/)).toBeNull();
  });

  it("recognizes only exact reserved identities", () => {
    expect(starterEffect(starterPack.effects[0]!.id)?.name).toBe("Gentle sharpen");
    expect(starterEffect("user-shader")).toBeUndefined();
  });
});

describe("about and provenance", () => {
  it("keeps included-content identities, licence status and runtime limits offline", () => {
    const html = renderToStaticMarkup(<AboutView catalog={empty} mutate={mutate} />);
    for (const effect of starterPack.effects) expect(html).toContain(effect.sha256);
    expect(html).toContain("Public distribution license pending");
    expect(html).toContain("Gamescope has been rendered only in a controlled test");
    expect(html).toContain("not rendering");
    expect(html).toContain("Verify included effects");
    expect(html).toContain("SIL Open Font License");
  });
  it("loads the third-party licence texts only when they are opened", async () => {
    vi.spyOn(basalto, "isDesktop").mockReturnValue(false);
    const { host } = await render(<AboutView catalog={empty} mutate={mutate} />);
    const licences = [...host.querySelectorAll("details")].find((item) => item.querySelector("summary")?.textContent === "Third-party licences")!;
    expect(host.textContent).toContain("/usr/share/doc/basalto/THIRD_PARTY_LICENSES.txt");
    expect(licences.querySelector("pre")!.textContent).toBe("Loading…");
    await act(async () => {
      licences.open = true;
      licences.dispatchEvent(new Event("toggle"));
    });
    // The file is about 240 KiB and is imported on demand; on a slow machine that takes over a second.
    await vi.waitFor(() => expect(licences.querySelector("pre")!.textContent).toContain("Third-party licences for Basalto"), { timeout: 15_000 });
    const text = licences.querySelector("pre")!.textContent!;
    expect(text).toContain("Source code of MPL-2.0 components");
    expect(text).toContain("crate tauri ");
    expect(text).toContain("npm   react ");
    await cleanup();
  }, 20_000);
  it("verifies rather than adds the collection, which is always registered", () => {
    const html = page(<AboutView catalog={allIncluded} mutate={mutate} />);
    expect(getByRole(html, "button", "Verify included effects")).toBeDefined();
  });
});
