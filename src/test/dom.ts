/**
 * Minimal jsdom helpers: mount React trees and find elements the way a user
 * or screen reader would, by role and accessible name. A deliberately small
 * subset of the ARIA rules, enough for this app's markup.
 */
import { act, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });

const mounted: Array<{ host: HTMLElement; root: Root }> = [];

/** Renders into a fresh container attached to the document. Call `cleanup` after each test. */
export async function render(ui: ReactNode): Promise<{ host: HTMLElement; rerender: (next: ReactNode) => Promise<void> }> {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  mounted.push({ host, root });
  await act(async () => root.render(ui));
  return { host, rerender: (next) => act(async () => root.render(next)) };
}

/** Puts server-rendered markup in a container so it can be queried like a live tree. */
export function parse(html: string): HTMLElement {
  const host = document.createElement("div");
  host.innerHTML = html;
  return host;
}

export async function cleanup(): Promise<void> {
  for (const { host, root } of mounted.splice(0)) {
    await act(async () => root.unmount());
    host.remove();
  }
}

type Name = string | RegExp;

const INPUT_ROLES: Record<string, string> = {
  checkbox: "checkbox", radio: "radio", range: "slider", number: "spinbutton", search: "searchbox",
  button: "button", submit: "button", reset: "button",
};

export function roleOf(element: Element): string | null {
  const explicit = element.getAttribute("role");
  if (explicit) return explicit.trim().split(/\s+/)[0] ?? null;
  switch (element.tagName) {
    case "BUTTON": return "button";
    case "A": return element.hasAttribute("href") ? "link" : null;
    case "INPUT": return INPUT_ROLES[(element as HTMLInputElement).type] ?? "textbox";
    case "TEXTAREA": return "textbox";
    case "SELECT": return "combobox";
    case "OPTION": return "option";
    case "ASIDE": return "complementary";
    case "NAV": return "navigation";
    case "MAIN": return "main";
    case "FORM": return "form";
    case "FIELDSET": case "DETAILS": return "group";
    case "SECTION": return element.hasAttribute("aria-label") || element.hasAttribute("aria-labelledby") ? "region" : null;
    case "H1": case "H2": case "H3": case "H4": case "H5": case "H6": return "heading";
    case "UL": case "OL": return "list";
    case "LI": return "listitem";
    case "IMG": return "img";
    default: return null;
  }
}

const normalize = (text: string) => text.replace(/\s+/g, " ").trim();

/** Text of a node, leaving out form controls so a wrapping <label> doesn't absorb option lists. */
function textOf(node: Node): string {
  if (node.nodeType === Node.TEXT_NODE) return node.textContent ?? "";
  if (!(node instanceof Element) || ["SELECT", "TEXTAREA", "INPUT"].includes(node.tagName)) return "";
  return [...node.childNodes].map(textOf).join("");
}

/** Looks an id up in the element's own tree, so detached (parsed) markup works too. */
function byId(from: Element, id: string): Element | null {
  const root = from.getRootNode() as Document | Element;
  if (root instanceof Document) return root.getElementById(id);
  return [...root.querySelectorAll("[id]")].find((node) => node.id === id) ?? null;
}

/** Roles whose accessible name may come from their content. */
const NAME_FROM_CONTENT = new Set(["button", "tab", "link", "heading", "option", "listitem", "checkbox", "radio"]);

export function nameOf(element: Element): string {
  const labelledBy = element.getAttribute("aria-labelledby");
  if (labelledBy) {
    return normalize(labelledBy.split(/\s+/).map((id) => byId(element, id)).map((node) => (node ? textOf(node) : "")).join(" "));
  }
  const label = element.getAttribute("aria-label");
  if (label) return normalize(label);
  if (element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement || element instanceof HTMLSelectElement) {
    const labels = [...(element.labels ?? [])];
    return normalize(labels.length ? labels.map(textOf).join(" ") : element.getAttribute("placeholder") ?? "");
  }
  if (element.tagName === "IMG") return normalize(element.getAttribute("alt") ?? "");
  if (element.tagName === "DETAILS") return normalize(textOf(element.querySelector(":scope > summary") ?? document.createElement("summary")));
  if (element.tagName === "FIELDSET") return normalize(textOf(element.querySelector(":scope > legend") ?? document.createElement("legend")));
  const role = roleOf(element);
  return role && NAME_FROM_CONTENT.has(role) ? normalize(textOf(element)) : "";
}

/** Hidden by `hidden`, `aria-hidden` or a closed <details> (its summary stays visible). */
export function isHidden(element: Element): boolean {
  if (element.closest("[hidden], [aria-hidden='true']")) return true;
  const details = element.parentElement?.closest("details");
  if (!details || details.open) return false;
  const summary = element.closest("summary");
  return !(summary && summary.parentElement === details);
}

function matches(actual: string, expected: Name): boolean {
  return typeof expected === "string" ? actual === expected : expected.test(actual);
}

export function queryAllByRole(container: ParentNode, role: string, name?: Name): HTMLElement[] {
  return [...container.querySelectorAll<HTMLElement>("*")].filter((element) =>
    roleOf(element) === role && !isHidden(element) && (name === undefined || matches(nameOf(element), name)));
}

export function queryByRole(container: ParentNode, role: string, name?: Name): HTMLElement | null {
  const found = queryAllByRole(container, role, name);
  if (found.length > 1) throw new Error(`Found ${found.length} ${role} elements named ${String(name)}`);
  return found[0] ?? null;
}

export function getByRole<T extends HTMLElement = HTMLElement>(container: ParentNode, role: string, name?: Name): T {
  const found = queryByRole(container, role, name);
  if (!found) {
    const available = queryAllByRole(container, role).map((element) => JSON.stringify(nameOf(element))).join(", ");
    throw new Error(`No ${role} named ${String(name)}. Available: ${available || "none"}`);
  }
  return found as T;
}

export async function click(element: HTMLElement): Promise<void> {
  await act(async () => element.click());
}

/** Replaces the value of a text field the way React's onChange observes it. */
export async function type(element: HTMLElement, text: string): Promise<void> {
  const prototype = element instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  await act(async () => {
    Object.getOwnPropertyDescriptor(prototype, "value")!.set!.call(element, text);
    element.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

export async function choose(select: HTMLElement, value: string): Promise<void> {
  await act(async () => {
    (select as HTMLSelectElement).value = value;
    select.dispatchEvent(new Event("change", { bubbles: true }));
  });
}

export async function submit(form: HTMLElement): Promise<void> {
  await act(async () => { form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })); });
}

export async function press(element: Element, key: string): Promise<void> {
  await act(async () => { element.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })); });
}

export function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}
