// Display metadata comes from the same embedded manifest used by the Rust core.
// Source materialization and catalog mutation remain native application services.
import manifest from "../../../crates/basalto-core/assets/starter/v3/manifest.json";

export type ScalarParameter = typeof manifest.effects[number]["parameters"][number];
export const starterPack = manifest;

export function starterEffect(id: string) {
  return starterPack.effects.find((effect) => effect.id === id);
}
