import type { Game } from "../../types/domain";

type EnvironmentKind = Game["executionEnvironment"]["kind"];
type GraphicsApi = Game["graphicsApi"];

/** Display names of execution environments and graphics APIs, shared by the game form, card and drawer. */
const ENVIRONMENT_LABEL: Record<EnvironmentKind, string> = {
  native: "Native",
  compatibilityLayer: "Compat layer",
  unknown: "Unknown",
};
const GRAPHICS_LABEL: Record<GraphicsApi, string> = {
  vulkan: "Vulkan",
  openGl: "OpenGL",
  direct3d: "Direct3D",
  unknown: "Unknown",
};

/** The game form's choices, in the order shown. */
export const ENVIRONMENT_OPTIONS = (Object.keys(ENVIRONMENT_LABEL) as EnvironmentKind[])
  .map((value) => ({ value, label: ENVIRONMENT_LABEL[value] }));
export const GRAPHICS_OPTIONS = (Object.keys(GRAPHICS_LABEL) as GraphicsApi[])
  .map((value) => ({ value, label: GRAPHICS_LABEL[value] }));

/** A game's environment on its card and drawer; a Wine runtime is named. */
export function environmentLabel(game: Game): string {
  const environment = game.executionEnvironment;
  if (environment.kind === "compatibilityLayer" && /wine/i.test(environment.runtime)) return "Wine";
  return ENVIRONMENT_LABEL[environment.kind];
}

/** A game's graphics API on its card and drawer, where a bare "Unknown" would not say what is unknown. */
export function graphicsLabel(game: Game): string {
  return game.graphicsApi === "unknown" ? "API unknown" : GRAPHICS_LABEL[game.graphicsApi];
}
