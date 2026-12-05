// @vitest-environment jsdom
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { basalto } from "../services/basalto";
import type { PreviewStatus } from "../types/preview";
import * as fixture from "../test/fixtures";
import { cleanup, click, deferred, getByRole, render } from "../test/dom";
import { mockNativeShell } from "../test/native";
import { WorkspaceSafety, previewPollDelay, useWorkspaceSafety } from "./WorkspaceSafety";

function Probe({ started }: { started: PreviewStatus }) {
  const safety = useWorkspaceSafety();
  return <><p>Session: {safety.preview?.id ?? "none"}</p><button onClick={() => safety.setPreview(started)}>Start</button></>;
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.spyOn(basalto, "isDesktop").mockReturnValue(true);
  mockNativeShell();
});
afterEach(async () => { await cleanup(); vi.restoreAllMocks(); vi.useRealTimers(); });

describe("preview status poller", () => {
  it("polls about six times a second only while a captured preview runs", async () => {
    expect(previewPollDelay(fixture.previewStatus({ presentation: "captured" }))).toBe(167);
    expect(previewPollDelay(fixture.previewStatus({ presentation: "captured", phase: "complete" }))).toBe(1000);
    expect(previewPollDelay(fixture.previewStatus({ presentation: "nativeWindow" }))).toBe(1000);
    expect(previewPollDelay(null)).toBe(1000);

    const poll = vi.spyOn(basalto, "previewStatus").mockResolvedValue(fixture.previewStatus({ presentation: "captured" }));
    await render(<WorkspaceSafety><p>Workspace</p></WorkspaceSafety>);
    expect(poll).toHaveBeenCalledTimes(1);
    await act(async () => vi.advanceTimersByTimeAsync(167));
    expect(poll).toHaveBeenCalledTimes(2);
    poll.mockResolvedValue(fixture.previewStatus({ presentation: "captured", phase: "complete" }));
    await act(async () => vi.advanceTimersByTimeAsync(167));
    expect(poll).toHaveBeenCalledTimes(3);
    await act(async () => vi.advanceTimersByTimeAsync(500));
    expect(poll).toHaveBeenCalledTimes(3);
    await act(async () => vi.advanceTimersByTimeAsync(500));
    expect(poll).toHaveBeenCalledTimes(4);
  });

  it("does not let a poll begun before Start overwrite the new session", async () => {
    const stale = deferred<PreviewStatus | null>();
    const poll = vi.spyOn(basalto, "previewStatus").mockResolvedValueOnce(null).mockReturnValueOnce(stale.promise).mockResolvedValue(null);
    const started = fixture.previewStatus({ id: "new-session" });
    const { host } = await render(<WorkspaceSafety><Probe started={started} /></WorkspaceSafety>);
    await act(async () => vi.advanceTimersByTimeAsync(1000));
    expect(poll).toHaveBeenCalledTimes(2);
    await click(getByRole(host, "button", "Start"));
    await act(async () => stale.resolve(null));
    expect(host.textContent).toContain("Session: new-session");
    expect(host.textContent).toContain("Preview running");
  });

  it("leaves the running-preview banner to a page that has its own Stop control", async () => {
    vi.spyOn(basalto, "previewStatus").mockResolvedValue(fixture.previewStatus());
    const { host, rerender } = await render(<WorkspaceSafety showPreviewBanner={false}><p>Preview page</p></WorkspaceSafety>);
    expect(host.textContent).not.toContain("Preview running");
    await rerender(<WorkspaceSafety><p>Other page</p></WorkspaceSafety>);
    expect(getByRole(host, "button", "Stop preview")).toBeDefined();
  });
});
