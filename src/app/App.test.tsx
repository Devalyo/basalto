import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";
import { basalto } from "../services/basalto";
import App from "./App";

describe("app shell", () => {
  afterEach(() => vi.restoreAllMocks());
  it("keeps labeled navigation with a wordmark, the current page marked and browser mode named", () => {
    vi.spyOn(basalto, "isDesktop").mockReturnValue(false);
    const html = renderToStaticMarkup(<App />);
    for (const label of ["Games", "Presets", "Shaders", "Preview", "Backends", "About", "Basalto"]) expect(html).toContain(label);
    expect(html).toContain('aria-current="page"');
    expect(html).toContain("Browser mode");
  });
});
