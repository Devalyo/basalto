import type { PreviewStatus } from "../../types/preview";

type FrameKind = "baseline" | "applied";
export type FrameReceipts = Partial<Record<FrameKind, string>>;

// Called by PreviewView's single frame-fetch chain, so at most one read is in flight.
export async function refreshPreviewFrames(
  status: PreviewStatus, loaded: FrameReceipts,
  read: (id: string, kind: FrameKind) => Promise<string>,
  current: () => boolean,
  publish: (id: string, kind: FrameKind, url: string) => void,
) {
  for (const kind of ["baseline", "applied"] as const) {
    if (!current()) return;
    const ready = kind === "baseline" ? status.baselineReady : status.appliedReady;
    const frame = kind === "baseline" ? status.baselineFrame : status.appliedFrame;
    const receipt = `${status.id}:${frame}`;
    if (!ready || loaded[kind] === receipt) continue;
    const url = await read(status.id, kind);
    if (!current()) return;
    loaded[kind] = receipt;
    publish(status.id, kind, url);
  }
}
