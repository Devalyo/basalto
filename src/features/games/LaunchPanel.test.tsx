import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";

import { basalto } from "../../services/basalto";
import type { PreparationResult } from "../../types/domain";
import * as fixture from "../../test/fixtures";
import { LaunchActions } from "./launch/LaunchActions";
import { formatElapsed, LaunchResult } from "./launch/LaunchResult";
import { PlanSummary } from "./launch/PlanSummary";
import { Readiness } from "./launch/Readiness";
import { LaunchPanel } from "./LaunchPanel";

const plan = fixture.plan({ execution: {
  backendId: "test-backend", program: "/games/a", arguments: ["--test"], environment: { TEST: "1" },
  generatedFiles: [{ path: "/test/config", contents: "setting=1" }],
  fileCopies: [{ source: "/test/effect", destination: "/test/installed/effect", lifetime: "untilExit" }],
} });
const ready = (result: PreparationResult) => ({ kind: "ready" as const, result });
const actions = (result: PreparationResult, launched = false) =>
  renderToStaticMarkup(<LaunchActions state={ready(result)} launched={launched} launching={false} onLaunch={() => {}} onRecheck={() => {}} />);

const started = { backendId: "vkbasalt", processId: 42, stdoutLogPath: "/logs/out", stderrLogPath: "/logs/err", compatibility: plan.compatibility };
const result = (status: Parameters<typeof LaunchResult>[0]["status"]) =>
  renderToStaticMarkup(<LaunchResult result={started} status={status} backendName="vkBasalt" />);

describe("launched game status", () => {
  it("says a started process does not confirm rendering while it runs", () => {
    for (const status of [null, { kind: "running" as const }, { kind: "unknown" as const }]) {
      const html = result(status);
      expect(html).toContain("Process started");
      expect(html).toContain("doesn’t confirm the game opened");
    }
  });
  it("reports a game that exits right away as a probable failure to start", () => {
    const html = result({ kind: "exited", elapsedMs: 400, code: 1, signal: null });
    expect(html).toContain("Exited");
    expect(html).toContain("exited 0.4 s after starting with vkBasalt, with code 1");
    expect(html).toContain("may not have started");
    expect(html).toContain('data-tone="bad"');
  });
  it("names the signal when one ended the game", () => {
    expect(result({ kind: "exited", elapsedMs: 900, code: null, signal: 11 })).toContain("stopped by signal 11");
  });
  it("reports a normal exit after a long run without the failure hint", () => {
    const html = result({ kind: "exited", elapsedMs: 125000, code: 0, signal: null });
    expect(html).toContain("exited 2 min 5 s after starting");
    expect(html).not.toContain("may not have started");
    expect(html).toContain('data-tone="off"');
  });
  it("formats elapsed time for people", () => {
    expect(formatElapsed(400)).toBe("0.4 s");
    expect(formatElapsed(12400)).toBe("12 s");
    expect(formatElapsed(61000)).toBe("1 min 1 s");
  });
});

describe("launch review", () => {
  it("lists file destinations and launch revalidation before any disclosure, with syntax on demand", () => {
    const html = renderToStaticMarkup(<PlanSummary result={plan} backendName="Test backend" />);
    const summary = html.slice(0, html.indexOf("<details"));
    expect(summary).toContain("/test/config");
    expect(summary).toContain("/test/installed/effect");
    expect(summary.match(/removed when the game exits/g)).toHaveLength(1);
    expect(summary).toContain("Checked again when you launch");
    expect(html).toContain("Launch details");
    expect(html).toContain("setting=1");
    expect(html).toContain("TEST=1");
    expect(html).toContain("Test backend");
  });
  it("states that readiness checks requirements, not rendering", () => {
    const html = renderToStaticMarkup(<Readiness state={ready(plan)} />);
    expect(html).toContain("Ready");
    expect(html).toContain("Requirements met");
    expect(html).toContain("not rendering");
  });
  it("keeps partial warnings visible and requires an explicit warning action", () => {
    const partial = { ...plan, compatibility: fixture.compatibility("partial", [{ code: "depth_buffer_unsupported", severity: "warning", message: "Depth unavailable" }]) };
    const readiness = renderToStaticMarkup(<Readiness state={ready(partial)} />);
    expect(readiness).toContain("Depth unavailable");
    expect(readiness).not.toContain("<details");
    expect(readiness).toContain("explicit OK");
    expect(actions(partial)).toContain("Launch with warnings");
    expect(actions(partial)).not.toContain(">Launch<");
  });
  it("never offers launch for an unsupported result", () => {
    const blocked = { ...plan, compatibility: fixture.compatibility("unsupported", [{ code: "shader_format_unsupported", severity: "error", message: "Format not supported" }]) };
    expect(actions(blocked)).toBe("");
    expect(renderToStaticMarkup(<Readiness state={ready(blocked)} />)).toContain("Blocked");
  });
  it("offers only a recheck after a process starts", () => {
    const html = actions(plan, true);
    expect(html).toContain("Check again");
    expect(html).not.toContain("Launch");
  });
  it("shows checking and idle states without a launch action", () => {
    expect(renderToStaticMarkup(<LaunchActions state={{ kind: "checking" }} launched={false} launching={false} onLaunch={() => {}} onRecheck={() => {}} />)).toBe("");
    expect(renderToStaticMarkup(<Readiness state={{ kind: "idle", reason: "Choose a preset to launch." }} />)).toContain("Choose a preset");
  });
  it("separates requirements from backend-specific reference runs", () => {
    const html = renderToStaticMarkup(<PlanSummary backendName="vkBasalt" result={{ ...plan, compatibility: { ...plan.compatibility,
      renderingEvidence: [{ shaderId: "untested", sourceSha256: null, references: [] }, {
        shaderId: "known", sourceSha256: "abc", references: [{ backendId: "vkbasalt", backendRevision: "pinned-build", environment: "llvmpipe", coverage: "Defaults only", evidence: "COMMON_EFFECTS.md" }],
      }],
    } }} />);
    expect(html).toContain("Untested: no controlled rendering record");
    expect(html).toContain("pinned-build: llvmpipe");
    expect(html).toContain("not necessarily yours");
  });
  it("omits the reference-run section when no evidence was sent", () => {
    expect(renderToStaticMarkup(<PlanSummary result={plan} backendName="vkBasalt" />)).not.toContain("Reference runs");
  });
});

describe("backend selector", () => {
  afterEach(() => vi.restoreAllMocks());

  it("lists a backend it has never seen by name and keeps it selected", () => {
    vi.spyOn(basalto, "isDesktop").mockReturnValue(false);
    // The third adapter of crates/basalto-core/tests/backend_extension.rs, as the game's saved choice.
    const html = renderToStaticMarkup(<LaunchPanel mutate={async () => true} catalog={fixture.catalog()}
      game={fixture.game({ backendPreference: { kind: "specific", backendId: "demo-env" } })}
      backends={[fixture.backend(), fixture.backend({ id: "gamescope", name: "Gamescope" }), fixture.backend({ id: "demo-env", name: "Demo (environment variable)", role: "experimental" })]} />);
    const options = [...html.matchAll(/<option value="([^"]*)"( selected="")?>([^<]*)<\/option>/g)].map((option) => `${option[1]}|${option[3]}${option[2] ? "|selected" : ""}`);
    expect(options).toContain("vkbasalt|vkBasalt");
    expect(options).toContain("gamescope|Gamescope");
    expect(options).toContain("demo-env|Demo (environment variable)|selected");
    expect(html).not.toContain("not found");
  });
});
