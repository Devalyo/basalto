import type { Catalog } from "./domain";

export type View = "games" | "presets" | "shaders" | "preview" | "backends" | "about";

export type CatalogMutation = (
  operation: () => Promise<Catalog>,
  /** A function is read after the operation succeeds. */
  successMessage: string | (() => string),
) => Promise<boolean>;
