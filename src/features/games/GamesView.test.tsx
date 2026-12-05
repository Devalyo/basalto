// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { WorkspaceSafety } from "../../app/WorkspaceSafety";
import { basalto } from "../../services/basalto";
import type { Catalog } from "../../types/domain";
import * as fixture from "../../test/fixtures";
import { cleanup, click, getByRole, queryAllByRole, render } from "../../test/dom";
import { mockNativeShell } from "../../test/native";
import { GamesView } from "./GamesView";

beforeEach(() => {
  vi.spyOn(basalto, "isDesktop").mockReturnValue(true);
  vi.spyOn(basalto, "previewStatus").mockResolvedValue(null);
  vi.spyOn(basalto, "preparePreset").mockRejectedValue(new Error("test stop"));
  vi.spyOn(basalto, "inGameChanges").mockResolvedValue(null);
  mockNativeShell();
});
afterEach(async () => { await cleanup(); vi.restoreAllMocks(); });

describe("games in the desktop app", () => {
  it("adds a game by its executable and offers only the Launch and Edit sections", async () => {
    const catalog: Catalog = fixture.catalog();
    const view = <WorkspaceSafety><GamesView catalog={catalog} backends={[]} mutate={async () => true} onNavigate={() => {}} /></WorkspaceSafety>;
    const { host } = await render(view);

    await click(getByRole(host, "button", "Add game"));
    const drawer = getByRole(host, "complementary", "Add game");
    expect(getByRole(drawer, "textbox", "Executable or command")).toBeTruthy();
    await click(getByRole(drawer, "button", "Close"));

    await click(getByRole(host, "button", "Game"));
    const tabs = queryAllByRole(getByRole(host, "complementary", "Game"), "tab").map((tab) => tab.textContent);
    expect(tabs).toEqual(["Launch", "Edit"]);
  });
});
