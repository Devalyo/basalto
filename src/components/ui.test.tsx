// @vitest-environment jsdom
import { act } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, click, getByRole, press, queryByRole, render } from "../test/dom";
import { Menu, MenuItem, TabPanel, Tabs } from "./ui";

afterEach(async () => { await cleanup(); vi.restoreAllMocks(); });

const TABS = [{ id: "launch", label: "Launch" }, { id: "setup", label: "Setup" }, { id: "edit", label: "Edit" }] as const;

describe("tabs", () => {
  it("roves focus with arrow keys, Home and End, and activates only on click or Enter", async () => {
    const onChange = vi.fn();
    const { host } = await render(<>
      <Tabs id="game" label="Game sections" tabs={TABS} active="launch" onChange={onChange} />
      <TabPanel id="game" active="launch">Body</TabPanel>
    </>);
    const tab = (name: string) => getByRole(host, "tab", name);
    expect([tab("Launch").tabIndex, tab("Setup").tabIndex, tab("Edit").tabIndex]).toEqual([0, -1, -1]);
    expect(getByRole(host, "tabpanel", "Launch").textContent).toBe("Body");
    expect(tab("Setup").getAttribute("aria-controls")).toBe(getByRole(host, "tabpanel").id);

    tab("Launch").focus();
    await press(tab("Launch"), "ArrowRight");
    expect(document.activeElement).toBe(tab("Setup"));
    await press(tab("Setup"), "End");
    expect(document.activeElement).toBe(tab("Edit"));
    await press(tab("Edit"), "ArrowRight");
    expect(document.activeElement).toBe(tab("Launch"));
    await press(tab("Launch"), "ArrowLeft");
    expect(document.activeElement).toBe(tab("Edit"));
    await press(tab("Edit"), "Home");
    expect(document.activeElement).toBe(tab("Launch"));
    expect(onChange).not.toHaveBeenCalled();

    await click(tab("Setup"));
    expect(onChange).toHaveBeenCalledWith("setup");
  });
});

describe("menu", () => {
  it("is a disclosure of plain buttons that closes on Escape, outside click and after an action", async () => {
    const remove = vi.fn();
    const { host } = await render(<><button>Elsewhere</button><Menu label="More actions for Look"><MenuItem danger aria-label="Delete Look" onClick={remove}>Delete</MenuItem></Menu></>);
    const trigger = getByRole(host, "button", "More actions for Look");
    expect(trigger.getAttribute("aria-expanded")).toBe("false");
    expect(queryByRole(host, "button", "Delete Look")).toBeNull();
    expect(host.querySelector('[role="menu"], [role="menuitem"]')).toBeNull();

    await click(trigger);
    expect(trigger.getAttribute("aria-expanded")).toBe("true");
    const item = getByRole(host, "button", "Delete Look");
    expect(item.textContent).toBe("Delete");
    expect(document.getElementById(trigger.getAttribute("aria-controls")!)?.contains(item)).toBe(true);
    item.focus();
    await press(item, "Escape");
    expect(trigger.getAttribute("aria-expanded")).toBe("false");
    expect(document.activeElement).toBe(trigger);

    await click(trigger);
    await act(async () => { getByRole(host, "button", "Elsewhere").dispatchEvent(new Event("pointerdown", { bubbles: true })); });
    expect(trigger.getAttribute("aria-expanded")).toBe("false");

    await click(trigger);
    await click(getByRole(host, "button", "Delete Look"));
    expect(remove).toHaveBeenCalledOnce();
    expect(trigger.getAttribute("aria-expanded")).toBe("false");
  });
});
