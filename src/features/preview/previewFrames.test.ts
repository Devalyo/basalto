import { describe, expect, it, vi } from "vitest";
import { refreshPreviewFrames, type FrameReceipts } from "./previewFrames";
import type { PreviewStatus } from "../../types/preview";
const status: PreviewStatus = { presentation: "captured", id: "one", phase: "live", scene: "texture", presetName: "Test", backendId: "test", evidenceDirectory: "/test", message: "", diagnostics: "", baselineReady: true, appliedReady: true, baselineFrame: 1, appliedFrame: 1 };
describe("live preview frame delivery", () => {
  it("serializes requests and only reloads changed frame sequences", async () => {
    const loaded: FrameReceipts = {};
    let inflight = 0;
    const read = vi.fn(async () => { expect(++inflight).toBe(1); await Promise.resolve(); inflight--; return "frame"; });
    const publish = vi.fn();
    await refreshPreviewFrames(status, loaded, read, () => true, publish);
    await refreshPreviewFrames(status, loaded, read, () => true, publish);
    expect(read).toHaveBeenCalledTimes(2);
    await refreshPreviewFrames({ ...status, appliedFrame: 2 }, loaded, read, () => true, publish);
    expect(read).toHaveBeenCalledTimes(3);
    expect(publish).toHaveBeenLastCalledWith("one", "applied", "frame");
  });
  it("discards a slow response after Start or unmount without queuing the other pane", async () => {
    const loaded: FrameReceipts = {};
    let current = true;
    let resolve!: (url: string) => void;
    const read = vi.fn(() => new Promise<string>(r => { resolve = r; }));
    const publish = vi.fn();
    const pending = refreshPreviewFrames(status, loaded, read, () => current, publish);
    current = false; resolve("stale frame"); await pending;
    expect(read).toHaveBeenCalledTimes(1);
    expect(publish).not.toHaveBeenCalled(); expect(loaded).toEqual({});
  });
  it("loads the same sequence for a new session and retries failed reads", async () => {
    const loaded: FrameReceipts = { baseline: "one:1", applied: "one:1" };
    const next = { ...status, id: "two", appliedReady: false };
    await expect(refreshPreviewFrames(next, loaded, async () => { throw Error("temporary failure"); }, () => true, vi.fn())).rejects.toThrow("temporary failure");
    expect(loaded.baseline).toBe("one:1");
    const publish = vi.fn();
    await refreshPreviewFrames(next, loaded, async () => "new", () => true, publish);
    expect(publish).toHaveBeenCalledOnce(); expect(loaded.baseline).toBe("two:1");
  });
});
