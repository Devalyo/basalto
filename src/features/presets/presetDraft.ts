import type { Preset, PresetEffect } from "../../types/domain";
import { starterEffect } from "../library/starterContent";
import { formatParameterText, parseParameterText } from "./parameters";

/**
 * A preset while it is edited. `id` is null until the first save.
 * `parameterDrafts` holds, per shader, the expert `name=value` text of effects
 * without sliders; `selected` is the effect shown in the inspector.
 */
export type Draft = {
  id: string | null;
  name: string;
  effects: PresetEffect[];
  parameterDrafts: Record<string, string>;
  selected: string | null;
};

export function emptyDraft(): Draft {
  return { id: null, name: "", effects: [], parameterDrafts: {}, selected: null };
}

export function draftFor(preset: Preset): Draft {
  return {
    id: preset.id,
    name: preset.name,
    effects: structuredClone(preset.effects),
    parameterDrafts: Object.fromEntries(preset.effects.map((effect) => [effect.shaderId, formatParameterText(effect.parameters)])),
    selected: preset.effects[0]?.shaderId ?? null,
  };
}

/** The preset a draft describes; throws when an expert parameter field doesn't parse. */
export function presetFromDraft(draft: Draft, id: string): Preset {
  const effects: PresetEffect[] = draft.effects.map((effect) => ({
    ...effect,
    parameters: starterEffect(effect.shaderId)?.parameters.length
      ? effect.parameters : parseParameterText(draft.parameterDrafts[effect.shaderId] ?? ""),
  }));
  return { id, name: draft.name.trim(), effects };
}

/** What an effect's row says under its name: off, its slider values, or where its parameters come from. */
export function summary(effect: PresetEffect, parameterText = ""): string {
  if (!effect.enabled) return "off";
  const included = starterEffect(effect.shaderId);
  if (!included) return parameterText.trim() ? "custom parameters" : "shader defaults";
  if (!included.parameters.length) return "fixed strength";
  return included.parameters.map((definition) => {
    const value = effect.parameters[definition.key];
    const shown = typeof value === "number" ? value : definition.default;
    return `${definition.label.replace(/\s*\(.*\)$/, "").toLowerCase()} ${shown}`;
  }).join(" · ");
}
