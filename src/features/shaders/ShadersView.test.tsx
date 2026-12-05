// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { WorkspaceSafety } from "../../app/WorkspaceSafety";
import { basalto } from "../../services/basalto";
import type { Catalog } from "../../types/domain";
import * as fixture from "../../test/fixtures";
import { cleanup, click, getByRole, queryByRole, render, type } from "../../test/dom";
import { mockNativeShell } from "../../test/native";
import { starterPack } from "../library/starterContent";
import { ShadersView } from "./ShadersView";

let host: HTMLElement;
let native: ReturnType<typeof mockNativeShell>;
const mutate = vi.fn(async (operation: () => Promise<Catalog>) => { await operation(); return true; });
beforeEach(() => {
  vi.spyOn(basalto, "isDesktop").mockReturnValue(true);
  vi.spyOn(basalto, "previewStatus").mockResolvedValue(null);
  native = mockNativeShell();
});
afterEach(async () => { await cleanup(); vi.restoreAllMocks(); mutate.mockClear(); });

async function mount(catalog: Catalog) {
  host = (await render(<WorkspaceSafety><ShadersView catalog={catalog} mutate={mutate} /></WorkspaceSafety>)).host;
}
const button = (name: string | RegExp, within: ParentNode = host) => getByRole<HTMLButtonElement>(within, "button", name);

describe("included shaders", () => {
  const [first, second] = starterPack.effects.map(effect => fixture.shader({ id: effect.id, name: effect.name }));

  it("hides an included shader from its ⋯ menu", async () => {
    const hide = vi.spyOn(basalto, "setShaderHidden").mockResolvedValue(fixture.emptyCatalog());
    await mount(fixture.catalog({ shaders: [first!, second!] }));
    await click(button(`More actions for ${first!.name}`));
    await click(button(`Hide ${first!.name}`));
    expect(hide).toHaveBeenCalledWith(first!.id, true);
  });

  it("reveals hidden shaders on request and shows them again", async () => {
    const show = vi.spyOn(basalto, "setShaderHidden").mockResolvedValue(fixture.emptyCatalog());
    await mount(fixture.catalog({ shaders: [first!, second!], hiddenShaderIds: [first!.id] }));
    expect(host.textContent).not.toContain(first!.name);
    await click(button("Show hidden (1)"));
    expect(host.textContent).toContain(first!.name);
    expect(button("Leave out hidden (1)").getAttribute("aria-pressed")).toBe("true");
    await click(button(`More actions for ${first!.name}`));
    await click(button(`Show ${first!.name}`));
    expect(show).toHaveBeenCalledWith(first!.id, false);
  });
});

describe("shader drawer", () => {
  it("imports a picked file with its detected format and texture folder", async () => {
    vi.spyOn(basalto, "pickShaderSource").mockResolvedValue("/home/user/Film.cube");
    vi.spyOn(basalto, "pickDirectory").mockResolvedValue("/home/user/Textures");
    const importShader = vi.spyOn(basalto, "importShader").mockResolvedValue(fixture.emptyCatalog());
    await mount(fixture.emptyCatalog());
    await click(button("Import shader"));
    const drawer = getByRole(host, "complementary", "Import shader");
    await type(getByRole(drawer, "textbox", "Name"), "Film look");
    await click(button("Browse for source file", drawer));
    expect(getByRole<HTMLInputElement>(drawer, "textbox", "Source file").value).toBe("/home/user/Film.cube");
    expect(button("LUT .cube", getByRole(drawer, "group", "Format")).getAttribute("aria-pressed")).toBe("true");
    await click(button("Add folder", getByRole(drawer, "group", "Texture folders")));
    expect(getByRole<HTMLInputElement>(drawer, "checkbox", "Requires external textures").checked).toBe(true);
    await click(button("Import shader", drawer));
    expect(importShader).toHaveBeenCalledWith({
      name: "Film look", sourcePath: "/home/user/Film.cube", format: "lutCube", includePaths: [], texturePaths: ["/home/user/Textures"],
      requirements: { depthBuffer: false, externalTextures: true, runtimeParameters: false },
    });
    expect(queryByRole(host, "complementary", "Import shader")).toBeNull();
  });

  it("keeps a picker failure next to its field and leaves the form usable", async () => {
    vi.spyOn(basalto, "pickShaderSource").mockRejectedValue(new Error("Portal unavailable"));
    await mount(fixture.emptyCatalog());
    await click(button("Import shader"));
    const drawer = getByRole(host, "complementary", "Import shader");
    await click(button("Browse for source file", drawer));
    expect(getByRole(drawer, "alert").textContent).toBe("Portal unavailable");
    expect(getByRole<HTMLInputElement>(drawer, "textbox", "Source file").disabled).toBe(false);
  });

  it("edits details from the ⋯ menu, guards the draft and saves", async () => {
    const shader = fixture.shader();
    const save = vi.spyOn(basalto, "saveShader").mockResolvedValue(fixture.catalog());
    await mount(fixture.catalog());
    await click(button("More actions for Effect"));
    await click(button("Edit Effect"));
    const drawer = getByRole(host, "complementary", "Edit shader");
    expect(getByRole<HTMLInputElement>(drawer, "textbox", "Source file").disabled).toBe(true);
    await type(getByRole(drawer, "textbox", "Name"), "Renamed");
    await click(getByRole(drawer, "checkbox", "Requires game depth data"));
    await click(button("Close", drawer));
    expect(native.confirm).toHaveBeenCalledWith("Discard unsaved changes?");
    expect(getByRole<HTMLInputElement>(drawer, "textbox", "Name").value).toBe("Renamed");
    await click(button("Save changes", drawer));
    expect(save).toHaveBeenCalledWith({ ...shader, name: "Renamed", requirements: { ...shader.requirements, depthBuffer: true } });
    expect(queryByRole(host, "complementary", "Edit shader")).toBeNull();
  });
});
