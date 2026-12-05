export type PreviewScene = "cube" | "texture" | "shading" | "desktop";
export type PreviewPresentation = "nativeWindow" | "captured";
export type PreviewPhase = "preparing" | "baseline" | "applied" | "live" | "complete" | "cancelled" | "failed";
export type PreviewPreset = { kind: "starter" | "saved"; id: string };
export interface PreviewReadiness {
  scenes: Array<{ id: PreviewScene; name: string; description: string; tool: string; program: string | null }>;
  missing: string[];
  windowMissing: string[];
  backendId: string;
  backendDescription: string;
  includedTool: { revision: string; directory: string; notices: string } | null;
}
export interface PreviewStatus {
  presentation: PreviewPresentation;
  id: string; phase: PreviewPhase; scene: PreviewScene; presetName: string; backendId: string;
  evidenceDirectory: string; message: string; baselineReady: boolean; appliedReady: boolean; diagnostics: string;
  baselineFrame: number; appliedFrame: number;
}
export function previewActive(status: PreviewStatus | null): boolean {
  return !!status && ["preparing", "baseline", "applied", "live"].includes(status.phase);
}

/** A preview preset as one string ("saved:<id>" or "starter:<id>"), for option values and navigation. */
export function presetKey({ kind, id }: PreviewPreset): string {
  return `${kind}:${id}`;
}

/** The preset a key names; a key that is not marked as saved names an included preset. */
export function parsePresetKey(key: string): PreviewPreset {
  return { kind: key.startsWith("saved:") ? "saved" : "starter", id: key.slice(key.indexOf(":") + 1) };
}
