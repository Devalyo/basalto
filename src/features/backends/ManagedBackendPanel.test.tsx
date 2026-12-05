import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { ManagedBackendCard, ManagedBuildDetails } from "./ManagedBackendPanel";
import type { ManagedBackendStatus } from "../../types/domain";

const status: ManagedBackendStatus = {
  version: "0.3.2.10", revision: "no-fxaa-1", platform: "Linux x86-64",
  payloadSha256: "abc123", payloadBytes: 2097152, destination: "/data/backends/vkbasalt",
  enabled: false, canEnable: true, updateAvailable: false, integrity: "bundled", message: "Offline payload included.", notices: "zlib / MIT / BSD notices",
};
const render = (value: ManagedBackendStatus | null = status, busy = false, desktop = true, error: string | null = null) =>
  renderToStaticMarkup(<ManagedBackendCard status={value} busy={busy} desktop={desktop} error={error} onAction={() => {}} onOpenAbout={() => {}} />);

describe("managed native backend readiness", () => {
  it("shows consent scope and pinned identity before enabling", () => {
    const html = render();
    for (const text of ["Enable native effects", "No download", "system-wide", "Build no-fxaa-1", "Included offline", "host libraries, not rendering", "A system vkBasalt install is used while this is off", "Build details and licences"]) expect(html).toContain(text);
    expect(html).not.toContain("Disable native effects");
    expect(html.indexOf("No download")).toBeLessThan(html.indexOf("Enable native effects"));
  });
  it("explains a superseded selection and offers the updated build", () => {
    const html = render({ ...status, updateAvailable: true, message: "An updated build is included." });
    expect(html).toContain("An updated build is included.");
    expect(html).toContain("Enable updated build");
    expect(render()).not.toContain("updated build");
  });
  it("offers disable without implying file removal or rendered success", () => {
    const html = render({ ...status, enabled: true, canEnable: false, integrity: "verified" });
    expect(html).toContain("Disable native effects");
    expect(html).toContain("retained files");
    expect(html).toContain("Files verified");
    expect(html).not.toContain("Enable native effects");
    expect(html).toContain("host libraries, not rendering");
  });
  it("cannot enable unsupported or damaged payloads", () => {
    const html = render({ ...status, canEnable: false, integrity: "needsAttention", message: "Changed file preserved" });
    expect(html).not.toContain("Enable native effects");
    expect(html).toContain("Changed file preserved");
    expect(html).toContain("Recheck readiness");
  });
  it("shows failures and disables actions while checking", () => {
    expect(render(status, false, true, "Host dependency missing")).toContain('role="alert"');
    expect(render(status, true)).toContain("disabled");
    expect(render(null, true)).toContain("Checking…");
  });
  it("does not fake native operations in browser mode", () => {
    const html = render(null, false, false);
    expect(html).toContain("Browser mode cannot install or test native graphics");
    expect(html).not.toContain("Enable native effects");
  });
  it("keeps destination, checksum, size and offline notices available on About", () => {
    const html = renderToStaticMarkup(<ManagedBuildDetails status={status} />);
    for (const text of ["no-fxaa-1", "abc123", "/data/backends/vkbasalt", "2.0 MiB", "no network transfer", "zlib / MIT / BSD"]) expect(html).toContain(text);
  });
});
