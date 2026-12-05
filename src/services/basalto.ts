import { invoke, type InvokeArgs } from "@tauri-apps/api/core";
import { confirm, open, type OpenDialogOptions } from "@tauri-apps/plugin-dialog";
import type { PreviewPresentation, PreviewPreset, PreviewReadiness, PreviewScene, PreviewStatus } from "../types/preview";
import {
  EMPTY_CATALOG,
  type ApplyResult,
  type InGameChanges,
  type LaunchStatus,
  type LiveUpdateResult,
  type BackendDescriptor,
  type Catalog,
  type CompatibilityResult,
  type Game,
  type ImportShaderRequest,
  type ManagedBackendStatus,
  type PreparationResult,
  type Preset,
  type Shader,
} from "../types/domain";

function isDesktop(): boolean {
  return "__TAURI_INTERNALS__" in window;
}

/**
 * Every native command goes through the Rust core. Browser mode (`npm run dev`)
 * has no data store and no native access, so a call fails with a clear message.
 */
async function desktopCall<T>(purpose: string, command: string, args?: InvokeArgs): Promise<T> {
  if (!isDesktop()) throw new Error(`Open the desktop app to ${purpose}.`);
  return invoke<T>(command, args);
}

async function pick(options: Omit<OpenDialogOptions, "multiple">): Promise<string | null> {
  if (!isDesktop()) return null;
  const selected = await open({ ...options, multiple: false });
  return typeof selected === "string" ? selected : null;
}

function backendPreference(backendId: string | null) {
  return backendId ? { kind: "specific", backendId } : null;
}

export const basalto = {
  isDesktop(): boolean {
    return isDesktop();
  },

  previewReadiness(): Promise<PreviewReadiness> {
    return desktopCall("run a real preview", "get_preview_readiness");
  },
  previewStatus(): Promise<PreviewStatus | null> {
    return desktopCall("run a real preview", "get_preview_status");
  },
  startPreview(scene: PreviewScene, preset: PreviewPreset, presentation: PreviewPresentation): Promise<PreviewStatus> {
    return desktopCall("run a real preview", "start_preview", { request: { scene, preset, presentation } });
  },
  stopPreview(id: string): Promise<void> {
    return desktopCall("stop a preview", "stop_preview", { id });
  },
  previewImage(id: string, image: "baseline" | "applied"): Promise<string> {
    return desktopCall("show preview captures", "get_preview_image", { id, image });
  },

  getManagedBackend(): Promise<ManagedBackendStatus> {
    return desktopCall("check the included vkBasalt build", "get_managed_backend");
  },
  enableManagedBackend(revision: string): Promise<ManagedBackendStatus> {
    return desktopCall("enable native effects", "enable_managed_backend", { revision });
  },
  disableManagedBackend(): Promise<ManagedBackendStatus> {
    return desktopCall("disable native effects", "disable_managed_backend");
  },

  pickShaderSource(extensions: string[]): Promise<string | null> {
    return pick({ directory: false, filters: [{ name: "Shader and LUT files", extensions }] });
  },
  pickDirectory(): Promise<string | null> {
    return pick({ directory: true });
  },
  pickLaunchProgram(): Promise<string | null> {
    return pick({ directory: false });
  },

  /** The desktop app's native confirmation dialog; resolves true only when the user accepts. */
  confirm(message: string): Promise<boolean> {
    return confirm(message, { title: "Basalto", kind: "warning" });
  },
  /**
   * Calls `handler` when the user asks to close the desktop window; the handler
   * may refuse with `event.preventDefault()`. Resolves to a function that stops listening.
   */
  async onCloseRequested(handler: (event: { preventDefault: () => void }) => void | Promise<void>): Promise<() => void> {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    return getCurrentWindow().onCloseRequested(handler);
  },

  /** Browser mode has no catalog: it shows an empty library rather than inventing one. */
  async getCatalog(): Promise<Catalog> {
    return isDesktop() ? invoke<Catalog>("get_catalog") : structuredClone(EMPTY_CATALOG);
  },
  saveGame(game: Game): Promise<Catalog> {
    return desktopCall("save games", "save_game", { game });
  },
  saveShader(shader: Shader): Promise<Catalog> {
    return desktopCall("save shaders", "save_shader", { shader });
  },
  importShader(request: ImportShaderRequest): Promise<Catalog> {
    return desktopCall("import shaders", "import_shader", { request });
  },
  savePreset(preset: Preset): Promise<Catalog> {
    return desktopCall("save presets", "save_preset", { preset });
  },
  addStarterContent(templateId: string | null): Promise<Catalog> {
    return desktopCall("add the included shader files", "add_starter_content", { templateId });
  },
  deleteGame(id: string): Promise<Catalog> {
    return desktopCall("delete games", "delete_game", { id });
  },
  deleteShader(id: string): Promise<Catalog> {
    return desktopCall("delete shaders", "delete_shader", { id });
  },
  setShaderHidden(id: string, hidden: boolean): Promise<Catalog> {
    return desktopCall("hide shaders", "set_shader_hidden", { id, hidden });
  },
  deletePreset(id: string): Promise<Catalog> {
    return desktopCall("delete presets", "delete_preset", { id });
  },

  /** Backends are detected by the Rust core; browser mode lists none. */
  async listBackends(): Promise<BackendDescriptor[]> {
    return isDesktop() ? invoke<BackendDescriptor[]>("list_backends") : [];
  },

  evaluateCompatibility(gameId: string, presetId: string, backendId: string): Promise<CompatibilityResult> {
    return desktopCall("compare backends", "evaluate_compatibility", { request: { gameId, presetId, backendId } });
  },
  /** Checks a launch with the backend the game's saved preference resolves to (no override). */
  preparePreset(gameId: string, presetId: string): Promise<PreparationResult> {
    return desktopCall("check a launch", "prepare_preset", { request: { gameId, presetId, backendPreference: null } });
  },
  /** Sends a saved preset to running games whose backend supports live updates. */
  applyPresetLive(presetId: string): Promise<LiveUpdateResult> {
    return desktopCall("update running games", "apply_preset_live", { presetId });
  },
  /** Sends an unsaved edit of a saved preset to the games it is assigned to. */
  applyPresetDraftLive(preset: Preset): Promise<LiveUpdateResult> {
    return desktopCall("update running games", "apply_preset_draft_live", { preset });
  },
  /** Changes made in the game's overlay to its assigned preset, ready to save. */
  inGameChanges(gameId: string): Promise<InGameChanges | null> {
    return desktopCall("read in-game changes", "in_game_changes", { gameId });
  },
  discardInGameChanges(gameId: string): Promise<void> {
    return desktopCall("discard in-game changes", "discard_in_game_changes", { gameId });
  },
  /** Sends a game's assigned preset (or no effects) to it if it is running. */
  applyGameLive(gameId: string): Promise<LiveUpdateResult> {
    return desktopCall("update running games", "apply_game_live", { gameId });
  },
  /** Read-only: whether a launched game is still running or how it ended. */
  launchStatus(processId: number): Promise<LaunchStatus> {
    return desktopCall("check the launched game", "launch_status", { processId });
  },
  applyPreset(gameId: string, presetId: string, backendId: string | null, allowPartial: boolean): Promise<ApplyResult> {
    return desktopCall("launch games", "apply_preset", {
      request: { gameId, presetId, backendPreference: backendPreference(backendId), allowPartial },
    });
  },
};
