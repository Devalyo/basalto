// @vitest-environment jsdom
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";
import { WorkspaceSafety } from "./WorkspaceSafety";
import { LaunchPanel } from "../features/games/LaunchPanel";
import { PreviewView } from "../features/preview/PreviewView";
import { GamesView } from "../features/games/GamesView";
import { basalto } from "../services/basalto";
import type { AppErrorDto, Catalog, CompatibilityResult, Preset } from "../types/domain";
import { starterPack } from "../features/library/starterContent";
import type { PreviewStatus } from "../types/preview";
import * as fixture from "../test/fixtures";
import { choose, cleanup, click, deferred, getByRole, queryAllByRole, queryByRole, render, type } from "../test/dom";
import { mockNativeShell } from "../test/native";

const catalog: Catalog = fixture.catalog({ games: [fixture.game({ backendPreference: { kind: "specific", backendId: "vkbasalt" } })] });
const game = catalog.games[0]!;
let host: HTMLElement;
let native: ReturnType<typeof mockNativeShell>;
beforeEach(() => {
  vi.spyOn(basalto, "isDesktop").mockReturnValue(false);
  vi.spyOn(basalto, "getCatalog").mockResolvedValue(structuredClone(catalog));
  vi.spyOn(basalto, "listBackends").mockResolvedValue([]);
  vi.spyOn(basalto, "previewStatus").mockResolvedValue(null);
  vi.spyOn(window, "confirm").mockReturnValue(false);
  // One answer for both dialogs: the native one asks the window.confirm mock.
  native = mockNativeShell();
  native.confirm.mockImplementation((message) => Promise.resolve(window.confirm(message)));
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(async () => { await cleanup(); vi.restoreAllMocks(); vi.useRealTimers(); });

async function mount(component = <App />) { host = (await render(component)).host; }
/** Feature panels get the real workspace lock and confirmation, as in the app. */
const safe = (component: React.ReactNode) => mount(<WorkspaceSafety>{component}</WorkspaceSafety>);
const button = (name: string | RegExp) => getByRole<HTMLButtonElement>(host, "button", name);
const press = async (name: string | RegExp) => click(button(name));
const openTab = async (name: string) => click(getByRole(host, "tab", name));
const current = () => getByRole(host, "navigation", "Main navigation").querySelector('[aria-current="page"]')?.textContent;
const nameInput = () => getByRole<HTMLInputElement>(host, "textbox", "Preset name");
// The workspace is the app's only <fieldset>; disabling it pauses every control inside.
const workspace = () => host.querySelector("fieldset") as HTMLFieldSetElement;
/** Opens the ⋯ menu when the action lives in one, then clicks Delete. */
async function deleteItem(name: string) {
  const menu = queryByRole(host, "button", `More actions for ${name}`);
  if (menu) await click(menu);
  await press(`Delete ${name}`);
}

describe("library interaction safety", () => {
  it("awaits the native confirmation promise and keeps a declined draft", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    const answer = deferred<boolean>();
    // The plugin overrides this DOM signature at runtime with Promise<boolean>.
    vi.mocked(window.confirm).mockReturnValue(answer.promise as unknown as boolean);
    await mount(); await press("Presets"); await press("Edit Look");
    await type(nameInput(), "Protected");
    await press("Games");
    expect(native.confirm).toHaveBeenCalledWith("Discard unsaved changes?");
    expect(current()).toBe("Presets");
    expect(button("Games").disabled).toBe(true);
    await act(async () => answer.resolve(false));
    expect(current()).toBe("Presets");
    expect(button("Games").disabled).toBe(false);
    expect(nameInput().value).toBe("Protected");
  });

  it.each([
    ["Games", "Game", "deleteGame", async () => { await press("Game"); await openTab("Edit"); }],
    ["Presets", "Look", "deletePreset", async () => {}],
    ["Shaders", "Effect", "deleteShader", async () => {}],
  ] as const)("requires resolved consent before deleting from %s", async (view, name, method, open) => {
    const remove = vi.spyOn(basalto, method).mockResolvedValue(catalog);
    const answer = deferred<boolean>();
    vi.mocked(window.confirm).mockReturnValue(answer.promise as unknown as boolean);
    await mount(); await press(view); await open();
    await deleteItem(name);
    expect(remove).not.toHaveBeenCalled();
    await act(async () => answer.resolve(false));
    expect(remove).not.toHaveBeenCalled();
    vi.mocked(window.confirm).mockReturnValue(Promise.resolve(true) as unknown as boolean);
    await deleteItem(name);
    expect(remove).toHaveBeenCalledOnce();
  });

  it("fails closed when the native confirmation dialog rejects", async () => {
    vi.mocked(window.confirm).mockImplementation(() => Promise.reject(new Error("Dialog unavailable")) as unknown as boolean);
    const remove = vi.spyOn(basalto, "deletePreset");
    await mount(); await press("Presets");
    await deleteItem("Look");
    expect(remove).not.toHaveBeenCalled();
    expect(host.textContent).toContain("Could not confirm the action. Nothing was changed.");
    expect(button("Games").disabled).toBe(false);
  });

  it("keeps a dirty preset on cancelled navigation and discards only after confirmation", async () => {
    await mount(); await press("Presets"); await press("Edit Look");
    await type(nameInput(), "Unsaved look");
    expect(host.textContent).toContain("Unsaved");
    await press("Games");
    expect(current()).toBe("Presets");
    expect(window.confirm).toHaveBeenCalledWith("Discard unsaved changes?");
    expect(nameInput().value).toBe("Unsaved look");
    vi.mocked(window.confirm).mockReturnValue(true);
    await press("Games"); expect(current()).toBe("Games");
  });

  it("asks before leaving a dirty editor for the preset list", async () => {
    await mount(); await press("Presets"); await press("Edit Look");
    await type(nameInput(), "Keep edit");
    await press("Back to presets");
    expect(nameInput().value).toBe("Keep edit");
    vi.mocked(window.confirm).mockReturnValue(true);
    await press("Back to presets");
    expect(queryByRole(host, "textbox", "Preset name")).toBeNull();
    expect(button("Create preset")).toBeDefined();
  });

  it("blocks repeated save and navigation while pending, retaining edits on failure", async () => {
    const save = deferred<Catalog>();
    const spy = vi.spyOn(basalto, "savePreset").mockReturnValue(save.promise);
    await mount(); await press("Presets"); await press("Edit Look");
    await type(nameInput(), "Keep this");
    const form = nameInput().form!;
    const submit = () => form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    await act(async () => { submit(); submit(); });
    expect(spy).toHaveBeenCalledTimes(1);
    expect(button("Games").disabled).toBe(true);
    expect(workspace().disabled).toBe(true);
    await act(async () => save.reject(new Error("Disk unavailable")));
    expect(getByRole(host, "alert").textContent).toContain("Disk unavailable");
    expect(nameInput().value).toBe("Keep this");
    expect(button("Games").disabled).toBe(false);
  });

  it("clears dirty state after a successful save and stays in the editor", async () => {
    vi.spyOn(basalto, "savePreset").mockImplementation(async preset => ({ ...catalog, presets: [preset] }));
    await mount(); await press("Presets"); await press("Edit Look");
    await type(nameInput(), "Saved look");
    await press("Save");
    expect(nameInput().value).toBe("Saved look");
    expect(host.textContent).not.toContain("Unsaved");
    await press("Games");
    expect(window.confirm).not.toHaveBeenCalled();
    expect(current()).toBe("Games");
  });

  it("sends a saved preset to running games and says which ones", async () => {
    vi.spyOn(basalto, "savePreset").mockImplementation(async preset => ({ ...catalog, presets: [preset] }));
    const live = vi.spyOn(basalto, "applyPresetLive").mockResolvedValue({ games: ["Quake"], skipped: [{ game: "TPS", reason: "vkBasalt can't run this: needs Vulkan." }] });
    await mount(); await press("Presets"); await press("Edit Look");
    await type(nameInput(), "Live look");
    await press("Save");
    expect(live).toHaveBeenCalledWith("preset");
    expect(host.textContent).toContain("Saved Live look. Live for Quake if running. Not live for TPS: vkBasalt can't run this: needs Vulkan.");
  });

  it("sends unsaved edits live and puts the saved preset back on discard", async () => {
    const draft = vi.spyOn(basalto, "applyPresetDraftLive").mockResolvedValue({ games: ["Game"], skipped: [] });
    const restore = vi.spyOn(basalto, "applyPresetLive").mockResolvedValue({ games: ["Game"], skipped: [] });
    await mount(); await press("Presets"); await press("Edit Look");
    expect(host.textContent).toContain("Live · ");
    await click(getByRole(host, "checkbox", /enabled/));
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 400)); });
    expect(draft).toHaveBeenCalledWith(expect.objectContaining({ id: "preset", effects: [expect.objectContaining({ enabled: false })] }));
    expect(restore).not.toHaveBeenCalled();
    vi.mocked(window.confirm).mockReturnValue(true);
    await press("Back to presets");
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
    expect(restore).toHaveBeenCalledWith("preset");
  });

  it("keeps failed catalog loading distinct from an empty library and supports retry", async () => {
    vi.mocked(basalto.getCatalog).mockRejectedValueOnce(new Error("Invalid catalog"));
    await mount(); expect(host.textContent).toContain("Unable to load your library");
    await press("Games"); expect(queryByRole(host, "button", "Game")).toBeNull();
    expect(host.textContent).not.toContain("No games yet");
    await press("Retry loading"); expect(button("Game")).toBeDefined();
  });

  it("shows a failed included-preset copy without opening an editor", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    vi.spyOn(basalto, "addStarterContent").mockRejectedValue(new Error("Read-only disk"));
    await mount(); await press("Presets");
    await press("Use Natural");
    expect(host.textContent!.split("Read-only disk")).toHaveLength(2);
    expect(queryByRole(host, "textbox", "Preset name")).toBeNull();
  });

  it("opens the editable copy after using an included preset", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    const copy: Preset = fixture.preset({ id: "copy", name: "Natural" });
    const add = vi.spyOn(basalto, "addStarterContent").mockResolvedValue({ ...catalog, presets: [...catalog.presets, copy] });
    await mount(); await press("Presets");
    await press("Use Natural");
    expect(add).toHaveBeenCalledWith("natural");
    expect(nameInput().value).toBe("Natural");
  });

  it("closes the matching editor only after deletion succeeds", async () => {
    const remove = vi.spyOn(basalto, "deletePreset").mockRejectedValueOnce(new Error("Cannot delete"))
      .mockResolvedValueOnce({ ...catalog, games: [], presets: [] });
    await mount(); await press("Presets"); await press("Edit Look");
    await type(nameInput(), "Draft");
    vi.mocked(window.confirm).mockReturnValue(true);
    await deleteItem("Look");
    expect(queryByRole(host, "textbox", "Preset name")).not.toBeNull();
    vi.mocked(window.confirm).mockReturnValue(false);
    await press("Games"); expect(current()).toBe("Presets");
    vi.mocked(window.confirm).mockReturnValue(true);
    await deleteItem("Look");
    expect(remove).toHaveBeenCalledTimes(2);
    expect(queryByRole(host, "textbox", "Preset name")).toBeNull();
  });

  it("builds a new preset from the effect picker", async () => {
    const save = vi.spyOn(basalto, "savePreset").mockImplementation(async preset => ({ ...catalog, presets: [...catalog.presets, preset] }));
    await mount(); await press("Presets"); await press("Create preset");
    expect(button("Save").disabled).toBe(true);
    await type(nameInput(), "Fresh");
    await click(getByRole(getByRole(host, "group", "Available shaders"), "button", "Add Effect"));
    expect(getByRole(host, "region", "Effects · 1").textContent).toContain("Effect");
    await press("Save");
    expect(save).toHaveBeenCalledWith(expect.objectContaining({ name: "Fresh", effects: [{ shaderId: "shader", enabled: true, parameters: {} }] }));
  });

  it("leaves hidden shaders out of the picker but keeps presets that use them", async () => {
    const hiddenShader = fixture.shader({ id: "hidden", name: "Tucked away" });
    vi.mocked(basalto.getCatalog).mockResolvedValue(fixture.catalog({
      shaders: [fixture.shader(), hiddenShader],
      presets: [fixture.preset({ effects: [{ shaderId: "hidden", enabled: true, parameters: {} }] })],
      hiddenShaderIds: ["hidden"],
    }));
    await mount(); await press("Presets"); await press("Edit Look");
    expect(getByRole(host, "region", "Effects · 1").textContent).toContain("Tucked away");
    await press("Add effect");
    const picker = getByRole(host, "group", "Available shaders");
    expect(queryByRole(picker, "button", "Add Tucked away")).toBeNull();
    expect(getByRole(picker, "button", "Add Effect")).toBeDefined();
  });

  it("protects browser unload and native close while a draft is dirty", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    await mount(); await press("Presets"); await press("Edit Look");
    await type(nameInput(), "Draft");
    const unload = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(unload); expect(unload.defaultPrevented).toBe(true);
    const preventDefault = vi.fn();
    expect(native.listening()).toBe(true);
    await act(async () => native.requestClose({ preventDefault }));
    expect(preventDefault).toHaveBeenCalledOnce();
    vi.mocked(window.confirm).mockReturnValue(true);
    await act(async () => native.requestClose({ preventDefault }));
    expect(preventDefault).toHaveBeenCalledOnce();
    const cleanUnload = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(cleanUnload); expect(cleanUnload.defaultPrevented).toBe(false);
  });

  it("blocks native close during a pending save without discarding the draft", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    const save = deferred<Catalog>(); vi.spyOn(basalto, "savePreset").mockReturnValue(save.promise);
    await mount(); await press("Presets"); await press("Edit Look"); await press("Save");
    const preventDefault = vi.fn();
    await act(async () => native.requestClose({ preventDefault }));
    expect(preventDefault).toHaveBeenCalledOnce();
    expect(window.confirm).not.toHaveBeenCalled();
    await act(async () => save.resolve(catalog));
  });

  it("asks before switching drawer tabs away from a dirty game form", async () => {
    await mount(); await press("Game"); await openTab("Edit");
    await type(getByRole(host, "textbox", "Name"), "Renamed");
    await openTab("Launch");
    expect(window.confirm).toHaveBeenCalledWith("Discard unsaved changes?");
    expect(getByRole<HTMLInputElement>(host, "textbox", "Name").value).toBe("Renamed");
    expect(getByRole(host, "tab", "Edit").getAttribute("aria-selected")).toBe("true");
  });
});

describe("application and collection contracts", () => {
  it("guards preview startup and exposes Stop after navigating away", async () => {
    vi.useFakeTimers();
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    vi.spyOn(basalto, "previewReadiness").mockResolvedValue(fixture.previewReadiness());
    const start = deferred<PreviewStatus>(); vi.spyOn(basalto, "startPreview").mockReturnValue(start.promise);
    const status = fixture.previewStatus();
    const stop = vi.spyOn(basalto, "stopPreview").mockImplementation(async () => { vi.mocked(basalto.previewStatus).mockResolvedValue({ ...status, phase: "cancelled" }); });
    await mount(); await press("Preview"); await press("Start preview");
    expect(button("Games").disabled).toBe(true);
    vi.mocked(basalto.previewStatus).mockResolvedValue(status);
    await act(async () => start.resolve(status));
    expect(host.textContent).not.toContain("Preview running");
    await press("Games");
    expect(host.textContent).toContain("Preview running");
    expect(workspace().disabled).toBe(true);
    await press("Stop preview"); expect(stop).toHaveBeenCalledWith("run");
    await act(async () => vi.advanceTimersByTimeAsync(1000));
    expect(workspace().disabled).toBe(false);
  });

  it("prepares as soon as the launch tab opens, with no backend override: the core applies the game's saved preference", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    const prepare = vi.spyOn(basalto, "preparePreset").mockRejectedValue(new Error("test stop"));
    await safe(<LaunchPanel game={game} catalog={catalog} backends={[]} mutate={async () => true} />);
    expect(prepare).toHaveBeenCalledWith("game", "preset");
    expect(getByRole(host, "alert").textContent).toContain("test stop");
    expect(button("Check again")).toBeDefined();
    expect(queryAllByRole(host, "button", /^Launch/)).toHaveLength(0);
  });

  it("persists preset and backend choices as the game's assignment", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    vi.spyOn(basalto, "preparePreset").mockRejectedValue(new Error("test stop"));
    const save = vi.spyOn(basalto, "saveGame").mockResolvedValue(catalog);
    const mutate = vi.fn(async (operation: () => Promise<Catalog>) => { await operation(); return true; });
    await safe(<LaunchPanel game={game} catalog={catalog} backends={[]} mutate={mutate} />);
    await choose(getByRole(host, "combobox", "Preset"), "");
    expect(save).toHaveBeenLastCalledWith(expect.objectContaining({ assignedPresetId: null }));
    await choose(getByRole(host, "combobox", "Backend"), "");
    expect(save).toHaveBeenLastCalledWith(expect.objectContaining({ backendPreference: { kind: "automatic" } }));
  });

  it("offers changes made in the in-game overlay for saving into the preset", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    vi.spyOn(basalto, "preparePreset").mockRejectedValue(new Error("test stop"));
    const changed = { ...catalog.presets[0]!, effects: [{ ...catalog.presets[0]!.effects[0]!, enabled: false }] };
    vi.spyOn(basalto, "inGameChanges").mockResolvedValue({ preset: changed, summary: ["Look off"] });
    const save = vi.spyOn(basalto, "savePreset").mockResolvedValue(catalog);
    const discard = vi.spyOn(basalto, "discardInGameChanges").mockResolvedValue();
    vi.spyOn(basalto, "applyPresetLive").mockResolvedValue({ games: [], skipped: [] });
    const mutate = vi.fn(async (operation: () => Promise<Catalog>) => { await operation(); return true; });
    await safe(<LaunchPanel game={game} catalog={catalog} backends={[]} mutate={mutate} />);
    expect(host.textContent).toContain("Changed in game: Look off");
    await press("Save to preset");
    expect(save).toHaveBeenCalledWith(changed);
    expect(discard).toHaveBeenCalledWith("game");
    expect(host.textContent).not.toContain("Changed in game");
  });

  it("uses a preset chosen in the game without saving anything else", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    vi.spyOn(basalto, "preparePreset").mockRejectedValue(new Error("test stop"));
    const other = { ...catalog.presets[0]!, id: "other", name: "Other" };
    const withOther = { ...catalog, presets: [...catalog.presets, other] };
    vi.spyOn(basalto, "inGameChanges").mockResolvedValue({ preset: other, summary: ["Preset Look → Other"] });
    const saveGame = vi.spyOn(basalto, "saveGame").mockResolvedValue(withOther);
    const savePreset = vi.spyOn(basalto, "savePreset").mockResolvedValue(withOther);
    const discard = vi.spyOn(basalto, "discardInGameChanges").mockResolvedValue();
    const live = vi.spyOn(basalto, "applyGameLive").mockResolvedValue({ games: [], skipped: [] });
    const mutate = vi.fn(async (operation: () => Promise<Catalog>) => { await operation(); return true; });
    await safe(<LaunchPanel game={game} catalog={withOther} backends={[]} mutate={mutate} />);
    expect(queryByRole(host, "button", "Save to preset")).toBeNull();
    await press("Use Other");
    expect(saveGame).toHaveBeenCalledWith(expect.objectContaining({ assignedPresetId: "other" }));
    expect(savePreset).not.toHaveBeenCalled();
    expect(discard).toHaveBeenCalledWith("game");
    expect(live).toHaveBeenCalledWith("game");
  });

  it("saves effects tried in the game as a new preset assigned to it", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    vi.spyOn(basalto, "preparePreset").mockRejectedValue(new Error("test stop"));
    const tried = { ...catalog.presets[0]!, effects: [] };
    vi.spyOn(basalto, "inGameChanges").mockResolvedValue({ preset: tried, summary: ["Removed Look"] });
    const savePreset = vi.spyOn(basalto, "savePreset").mockResolvedValue(catalog);
    const saveGame = vi.spyOn(basalto, "saveGame").mockResolvedValue(catalog);
    vi.spyOn(basalto, "discardInGameChanges").mockResolvedValue();
    vi.spyOn(basalto, "applyGameLive").mockResolvedValue({ games: [], skipped: [] });
    const mutate = vi.fn(async (operation: () => Promise<Catalog>) => { await operation(); return true; });
    await safe(<LaunchPanel game={game} catalog={catalog} backends={[]} mutate={mutate} />);
    await press("Save as new preset");
    const saved = savePreset.mock.calls[0]![0];
    expect(saved.id).not.toBe(tried.id);
    expect(saved.name).toBe(`${tried.name} (in game)`);
    expect(saved.effects).toEqual([]);
    expect(saveGame).toHaveBeenCalledWith(expect.objectContaining({ assignedPresetId: saved.id }));
  });

  it("shows a game whose saved backend no longer exists as not found, with no launch", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    const legacy = { ...game, backendPreference: { kind: "specific" as const, backendId: "proton-reshade" } };
    vi.spyOn(basalto, "preparePreset").mockRejectedValue({ code: "backend_not_found", message: "backend proton-reshade was not found" } satisfies AppErrorDto);
    vi.spyOn(basalto, "inGameChanges").mockResolvedValue(null);
    await safe(<LaunchPanel game={legacy} catalog={{ ...catalog, games: [legacy] }} backends={[fixture.backend()]} mutate={async () => true} />);
    const select = getByRole<HTMLSelectElement>(host, "combobox", "Backend");
    expect(select.value).toBe("proton-reshade");
    expect(select.selectedOptions[0]?.textContent).toBe("proton-reshade · not found");
    expect(host.textContent).toContain("backend proton-reshade was not found");
    expect(queryByRole(host, "button", /^Launch/)).toBeNull();
  });

  it("shows no overlay hint for a backend that reports no in-game overlay", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    vi.spyOn(basalto, "preparePreset").mockResolvedValue(fixture.plan());
    vi.spyOn(basalto, "inGameChanges").mockResolvedValue(null);
    // A system vkBasalt install resolves to the same backend id, without the overlay.
    await safe(<LaunchPanel game={game} catalog={catalog} backends={[fixture.backend({ inGameOverlay: null })]} mutate={async () => true} />);
    expect(host.textContent).toContain("Launch");
    expect(host.textContent).not.toContain("Basalto overlay");
  });

  it("checks for in-game changes again when Basalto's window regains focus", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    const prepare = vi.spyOn(basalto, "preparePreset").mockResolvedValue(fixture.plan());
    const check = vi.spyOn(basalto, "inGameChanges").mockResolvedValue(null);
    await safe(<LaunchPanel game={game} catalog={catalog} backends={[fixture.backend({ inGameOverlay: { toggleKey: "End" } })]} mutate={async () => true} />);
    // One queue: the launch check is asked for first, the in-game check after it.
    expect(prepare.mock.invocationCallOrder[0]).toBeLessThan(check.mock.invocationCallOrder[0]!);
    expect(host.textContent).not.toContain("Changed in game");
    // The hint names the key the resolved backend reports for its overlay.
    expect(host.textContent).toContain("Press End in the game for the Basalto overlay");
    check.mockResolvedValue({ preset: catalog.presets[0]!, summary: ["Look off"] });
    await act(async () => { window.dispatchEvent(new Event("focus")); });
    expect(check).toHaveBeenCalledTimes(2);
    expect(host.textContent).toContain("Changed in game: Look off");
  });

  it("does not launch a partial plan until the warning action is clicked", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    const partial = fixture.plan({ compatibility: fixture.compatibility("partial", [{ code: "execution_environment_unsupported", severity: "warning", message: "Review this" }]) });
    vi.spyOn(basalto, "preparePreset").mockResolvedValue(partial);
    const apply = vi.spyOn(basalto, "applyPreset").mockRejectedValue(new Error("test stop"));
    await safe(<LaunchPanel game={game} catalog={catalog} backends={[]} mutate={async () => true} />);
    expect(host.textContent).toContain("Review this");
    expect(queryByRole(host, "button", "Launch")).toBeNull();
    expect(apply).not.toHaveBeenCalled();
    await press("Launch with warnings");
    expect(apply).toHaveBeenCalledWith("game", "preset", "vkbasalt", true);
    expect(host.textContent).toContain("test stop");
  });

  it("reports a started process without claiming rendered effects", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    const ready = fixture.plan();
    vi.spyOn(basalto, "preparePreset").mockResolvedValue(ready);
    vi.spyOn(basalto, "applyPreset").mockResolvedValue({ backendId: "vkbasalt", processId: 42, stdoutLogPath: "/out", stderrLogPath: "/err", compatibility: ready.compatibility });
    await safe(<LaunchPanel game={game} catalog={catalog} backends={[]} mutate={async () => true} />);
    await press("Launch");
    expect(host.textContent).toContain("PID 42");
    expect(host.textContent).toContain("doesn’t confirm the game opened or effects rendered");
    expect(queryAllByRole(host, "button", /^Launch/)).toHaveLength(0);
  });

  it("holds the workspace lock until every backend comparison returns", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    vi.mocked(basalto.listBackends).mockResolvedValue([fixture.backend()]);
    vi.spyOn(basalto, "preparePreset").mockResolvedValue(fixture.plan());
    const check = deferred<CompatibilityResult>();
    const evaluate = vi.spyOn(basalto, "evaluateCompatibility").mockReturnValue(check.promise);
    await mount(); await press("Game");
    await press("Compare backends");
    expect(workspace().disabled).toBe(true);
    expect(button("Games").disabled).toBe(true);
    await act(async () => check.resolve(fixture.compatibility()));
    expect(evaluate).toHaveBeenCalledOnce();
    expect(workspace().disabled).toBe(false);
    expect(button("Hide comparison")).toBeDefined();
    expect(getByRole(host, "group", "Backend comparison").textContent).toContain("vkBasalt");
  });

  it("reports a failed backend refresh without replacing the workspace", async () => {
    await mount(); await press("Backends");
    vi.mocked(basalto.listBackends).mockRejectedValueOnce(new Error("Detection failed"));
    await press("Refresh detection");
    expect(current()).toBe("Backends");
    expect(getByRole(host, "alert").textContent).toContain("Detection failed");
    expect(host.textContent).not.toContain("Unable to load your library");
  });

  it("does not prepare in browser mode", async () => {
    const prepare = vi.spyOn(basalto, "preparePreset");
    await safe(<LaunchPanel game={game} catalog={catalog} backends={[]} mutate={async () => true} />);
    expect(prepare).not.toHaveBeenCalled();
    expect(host.textContent).toContain("Open the desktop app");
  });

  it("lists all manifest templates without requiring saved copies", async () => {
    await safe(<PreviewView catalog={{ ...catalog, presets: [] }} onBackends={() => {}} />);
    const options = [...getByRole<HTMLSelectElement>(host, "combobox", "Preset").options].map(option => option.value);
    expect(options).toEqual(starterPack.presets.map(item => `starter:${item.id}`));
  });

  it("registers a game from the add drawer and opens it for launch", async () => {
    const save = vi.spyOn(basalto, "saveGame").mockImplementation(async added => ({ ...catalog, games: [...catalog.games, added] }));
    await mount(); await press("Add game");
    const drawer = getByRole(host, "complementary", "Add game");
    await type(getByRole(drawer, "textbox", "Name"), "New game");
    await type(getByRole(drawer, "textbox", "Executable or command"), "/usr/bin/new");
    await press("Save game");
    expect(save).toHaveBeenCalledWith(expect.objectContaining({ name: "New game", assignedPresetId: null, backendPreference: { kind: "automatic" } }));
    const opened = getByRole(host, "complementary", "New game");
    expect(getByRole(opened, "tab", "Launch").getAttribute("aria-selected")).toBe("true");
  });

  it("routes first-run steps to the right place", async () => {
    vi.mocked(basalto.getCatalog).mockResolvedValue({ ...catalog, games: [] });
    await mount();
    await click(getByRole(getByRole(host, "region", "Setup"), "button", /Enable a backend/));
    expect(current()).toBe("Backends");
  });

  it("bounds large libraries and filters across pages", async () => {
    const large = { ...catalog, games: Array.from({ length: 1000 }, (_, i) => fixture.game({ id: String(i), name: `Game ${i}` })) };
    await mount(<GamesView catalog={large} backends={[]} mutate={async () => true} onNavigate={() => {}} />);
    const tiles = () => queryAllByRole(host, "button", /^Game \d+$/);
    expect(tiles()).toHaveLength(40);
    await press("Next"); expect(tiles()[0]?.textContent).toBe("Game 40");
    const search = getByRole(host, "searchbox", "Search games");
    await type(search, "Game 999");
    expect(tiles().map(tile => tile.textContent)).toEqual(["Game 999"]);
    await type(search, "Unmatched");
    expect(host.textContent).toContain("No games match");
    await press("Clear search");
    expect(tiles()).toHaveLength(40);
    expect(tiles()[0]?.textContent).toBe("Game 0");
  });
});
