// @vitest-environment jsdom
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { WorkspaceSafety } from "../../app/WorkspaceSafety";
import { basalto } from "../../services/basalto";
import { PreviewComparison, PreviewView } from "./PreviewView";
import { previewActive } from "../../types/preview";
import * as fixture from "../../test/fixtures";
import { cleanup, click, deferred, getByRole, isHidden, parse, queryAllByRole, queryByRole, render } from "../../test/dom";
import { mockNativeShell } from "../../test/native";

const result = fixture.previewStatus({ presentation: "captured", id: "session", phase: "complete", message: "Captured frames; inspect visually.", baselineReady: true, appliedReady: true, baselineFrame: 20, appliedFrame: 19, diagnostics: "<untrusted log>" });
const empty = fixture.emptyCatalog();
beforeEach(() => { vi.spyOn(basalto, "isDesktop").mockReturnValue(false); mockNativeShell(); });
afterEach(async () => { await cleanup(); vi.restoreAllMocks(); vi.useRealTimers(); });

describe("real preview feedback", () => {
  it("does not invent images for an empty session", () => {
    expect(renderToStaticMarkup(<PreviewComparison status={null} />)).toBe("");
  });
  it("labels actual frames and qualitative limits", () => {
    const html = renderToStaticMarkup(<PreviewComparison status={result} baseline="data:image/png;base64,AA" applied="data:image/png;base64,BB" />);
    expect(html).toContain("actual native test capture"); expect(html).toContain("not synchronized");
    expect(html).toContain("not benchmark scores"); expect(html).toContain("&lt;untrusted log&gt;");
  });
  it("shows failure without a fabricated applied frame", () => {
    const page = parse(renderToStaticMarkup(<PreviewComparison status={{ ...result, phase: "failed", message: "Shader compile failed", appliedReady: false }} />));
    expect(page.textContent).toContain("Shader compile failed");
    expect(queryByRole(page, "img")).toBeNull();
  });
  it("keeps browser mode honest and start disabled", () => {
    const page = parse(renderToStaticMarkup(<PreviewView catalog={empty} onBackends={() => {}} />));
    expect(page.textContent).toContain("doesn’t simulate shader output");
    expect(getByRole<HTMLButtonElement>(page, "button", "Start preview").disabled).toBe(true);
    const groups = [...getByRole(page, "combobox", "Preset").querySelectorAll("optgroup")].map(group => group.label);
    expect(groups[0]).toContain("no library changes");
  });
  it("keeps one primary action with mode and limits visible, and requirements on demand", () => {
    const page = parse(renderToStaticMarkup(<PreviewView catalog={empty} onBackends={() => {}} />));
    expect(page.querySelectorAll(".bg-ember")).toHaveLength(1); // one primary (ember) action
    expect(queryByRole(page, "button", "Stop preview")).toBeNull();
    expect(queryByRole(page, "button", "Backend setup")).toBeNull();
    expect(getByRole(getByRole(page, "group", "Mode"), "button", "Captured frames")).toBeDefined();
    expect(page.textContent).toContain("Native Vulkan only");
    expect(page.textContent).toContain("Not a game test");
    const requirements = getByRole(page, "group", "Requirements");
    expect(requirements.tagName).toBe("DETAILS");
    expect(isHidden(requirements.querySelector("button")!)).toBe(true);
    expect(requirements.querySelector("button")?.textContent).toBe("Recheck readiness");
  });
  it("distinguishes active, cancelled, failed and complete states", () => {
    for (const phase of ["preparing", "baseline", "applied", "live"] as const) expect(previewActive({ ...result, phase })).toBe(true);
    for (const phase of ["complete", "cancelled", "failed"] as const) expect(previewActive({ ...result, phase })).toBe(false);
    expect(previewActive(null)).toBe(false);
  });
  it("distinguishes live motion from retained final frames without an FPS claim", () => {
    const live = renderToStaticMarkup(<PreviewComparison status={{ ...result, phase: "live" }} />);
    expect(live).toContain("Live · sampled motion");
    expect(live).toContain("not game FPS");
    expect(live).toContain("baseline 20, applied 19");
    expect(renderToStaticMarkup(<PreviewComparison status={result} />)).toContain("Stopped · final frames kept");
  });
  it("never displays stale captures or sampled-refresh wording for a native window", () => {
    const html = renderToStaticMarkup(<PreviewComparison status={{ ...result, presentation: "nativeWindow", phase: "live" }} baseline="data:image/png;base64,OLD" />);
    expect(html).toContain("Comparison in a separate window");
    expect(html).toContain("without a capture-refresh cap");
    expect(queryByRole(parse(html), "img")).toBeNull();
    expect(html).not.toContain("6/s");
    expect(html).not.toContain("baseline 20");
    expect(renderToStaticMarkup(<PreviewComparison status={{ ...result, presentation: "nativeWindow", phase: "cancelled" }} />)).toContain("Comparison window closed");
  });
});

describe("captured frames", () => {
  it("reads one capture at a time from the shared status and shows it for that session only", async () => {
    vi.useFakeTimers();
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    vi.spyOn(basalto, "previewReadiness").mockResolvedValue(fixture.previewReadiness());
    const live = fixture.previewStatus({ presentation: "captured", phase: "live", baselineReady: true, baselineFrame: 1 });
    vi.spyOn(basalto, "previewStatus").mockResolvedValue(live);
    const frame = deferred<string>();
    const read = vi.spyOn(basalto, "previewImage").mockReturnValueOnce(frame.promise).mockResolvedValue("data:image/png;base64,F2");
    const { host } = await render(<WorkspaceSafety showPreviewBanner={false}><PreviewView catalog={empty} onBackends={() => {}} /></WorkspaceSafety>);
    await act(async () => vi.advanceTimersByTimeAsync(167 * 3));
    expect(read).toHaveBeenCalledTimes(1);
    expect(read).toHaveBeenCalledWith("run", "baseline");
    await act(async () => frame.resolve("data:image/png;base64,F1"));
    expect(getByRole(host, "img", "Original: actual native test capture").getAttribute("src")).toBe("data:image/png;base64,F1");

    vi.mocked(basalto.previewStatus).mockResolvedValue({ ...live, baselineFrame: 2 });
    await act(async () => vi.advanceTimersByTimeAsync(167));
    expect(read).toHaveBeenCalledTimes(2);
    expect(getByRole(host, "img", "Original: actual native test capture").getAttribute("src")).toBe("data:image/png;base64,F2");

    vi.mocked(basalto.previewStatus).mockResolvedValue(fixture.previewStatus({ id: "next", presentation: "captured", phase: "live" }));
    await act(async () => vi.advanceTimersByTimeAsync(167));
    expect(queryAllByRole(host, "img")).toHaveLength(0);
  });
});

describe("stopping from the preview page", () => {
  it("stops the session the workspace tracks and keeps a failure on the page", async () => {
    vi.mocked(basalto.isDesktop).mockReturnValue(true);
    vi.spyOn(basalto, "previewReadiness").mockResolvedValue(fixture.previewReadiness());
    vi.spyOn(basalto, "previewStatus").mockResolvedValue(fixture.previewStatus());
    const stop = vi.spyOn(basalto, "stopPreview").mockRejectedValue({ code: "execution", message: "execution failed: could not stop" });
    const { host } = await render(<WorkspaceSafety showPreviewBanner={false}><PreviewView catalog={empty} onBackends={() => {}} /></WorkspaceSafety>);
    await click(await vi.waitFor(() => getByRole(host, "button", "Stop preview")));
    expect(stop).toHaveBeenCalledWith("run");
    expect(getByRole(host, "alert").textContent).toContain("execution failed: could not stop");
    expect(getByRole<HTMLButtonElement>(host, "button", "Stop preview").disabled).toBe(false);
  });
});
