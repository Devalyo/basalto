// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { confirm } from "@tauri-apps/plugin-dialog";
import { basalto } from "./basalto";

const nativeWindow = vi.hoisted(() => ({ onCloseRequested: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn().mockResolvedValue({}) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ confirm: vi.fn(), open: vi.fn() }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => nativeWindow }));
beforeEach(() => { Object.defineProperty(window, "__TAURI_INTERNALS__", { configurable: true, value: {} }); });
afterEach(() => { Reflect.deleteProperty(window, "__TAURI_INTERNALS__"); vi.clearAllMocks(); });

describe("backend preference IPC", () => {
  it("delegates an absent override to the saved game preference", async () => {
    await basalto.preparePreset("game", "preset");
    expect(invoke).toHaveBeenCalledWith("prepare_preset", { request: { gameId: "game", presetId: "preset", backendPreference: null } });
    await basalto.applyPreset("game", "preset", null, false);
    expect(invoke).toHaveBeenLastCalledWith("apply_preset", { request: { gameId: "game", presetId: "preset", backendPreference: null, allowPartial: false } });
  });

  it("serializes an explicit override and partial-compatibility consent", async () => {
    await basalto.applyPreset("game", "preset", "vkbasalt", true);
    expect(invoke).toHaveBeenCalledWith("apply_preset", { request: { gameId: "game", presetId: "preset", backendPreference: { kind: "specific", backendId: "vkbasalt" }, allowPartial: true } });
    await basalto.applyPresetLive("preset");
    expect(invoke).toHaveBeenLastCalledWith("apply_preset_live", { presetId: "preset" });
    await basalto.applyGameLive("game");
    expect(invoke).toHaveBeenLastCalledWith("apply_game_live", { gameId: "game" });
  });

  it("asks the core how a launched game is doing by its process ID", async () => {
    await basalto.launchStatus(42);
    expect(invoke).toHaveBeenLastCalledWith("launch_status", { processId: 42 });
  });
});

describe("native dialog and window", () => {
  it("confirms through a native warning dialog titled Basalto", async () => {
    vi.mocked(confirm).mockResolvedValue(true);
    expect(await basalto.confirm("Discard unsaved changes?")).toBe(true);
    expect(confirm).toHaveBeenCalledWith("Discard unsaved changes?", { title: "Basalto", kind: "warning" });
  });

  it("listens for the window's close request and returns the function that stops listening", async () => {
    const unlisten = () => {};
    const handler = () => {};
    nativeWindow.onCloseRequested.mockResolvedValue(unlisten);
    expect(await basalto.onCloseRequested(handler)).toBe(unlisten);
    expect(nativeWindow.onCloseRequested).toHaveBeenCalledWith(handler);
  });
});

describe("browser mode", () => {
  beforeEach(() => { Reflect.deleteProperty(window, "__TAURI_INTERNALS__"); });

  it("shows an empty library and no backends instead of inventing data", async () => {
    expect(await basalto.getCatalog()).toEqual({ schemaVersion: 1, games: [], shaders: [], presets: [], hiddenShaderIds: [] });
    expect(await basalto.listBackends()).toEqual([]);
    expect(invoke).not.toHaveBeenCalled();
  });

  it("refuses every write with a desktop-app message and never calls native code", async () => {
    const writes = [
      () => basalto.saveGame({} as never), () => basalto.saveShader({} as never), () => basalto.importShader({} as never),
      () => basalto.savePreset({} as never), () => basalto.deleteGame("id"), () => basalto.deleteShader("id"), () => basalto.setShaderHidden("id", true),
      () => basalto.deletePreset("id"), () => basalto.addStarterContent(null), () => basalto.applyPreset("g", "p", null, false),
    ];
    for (const write of writes) await expect(write()).rejects.toThrow(/^Open the desktop app to /);
    expect(invoke).not.toHaveBeenCalled();
  });
});
