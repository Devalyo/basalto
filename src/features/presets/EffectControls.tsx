import { useId } from "react";

import { btn, Icon, Message, Tag } from "../../components/ui";
import type { PresetEffect } from "../../types/domain";
import type { ScalarParameter } from "../library/starterContent";

/**
 * Labeled, range-checked controls for included effects. The preset editor sends
 * each change to games running with a backend that takes live updates; elsewhere
 * the values apply on the next Preview or launch.
 */
export function EffectControls({ definitions, values, disabled, onChange }: {
  definitions: ScalarParameter[];
  values: PresetEffect["parameters"];
  disabled: boolean;
  onChange: (values: PresetEffect["parameters"]) => void;
}) {
  const id = useId();
  const unknown = Object.keys(values).filter(key => !definitions.some(item => item.key === key));
  return <div className="grid gap-24">
    {unknown.length > 0 && <Message tone="error">Unrecognized settings: {unknown.join(", ")}. Reset this effect before applying.</Message>}
    {definitions.map(definition => {
      const raw = values[definition.key];
      const value = typeof raw === "boolean" ? "" : raw ?? definition.default;
      const numeric = typeof value === "number" && Number.isFinite(value) ? value : definition.default;
      const fill = Math.min(100, Math.max(0, ((numeric - definition.min) / (definition.max - definition.min)) * 100));
      const set = (next: string) => onChange({ ...values, [definition.key]: next === "" ? "" : Number(next) });
      return <div className="grid gap-8" key={definition.key}>
        <div className="flex justify-between items-center gap-12 [&_label]:text-15 [&_label]:font-semibold">
          <label htmlFor={`${id}-${definition.key}`}>{definition.label}</label>
          <input className="w-88 min-h-36 px-10 bg-surface font-mono text-13 text-right [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-inner-spin-button]:m-0 [&::-webkit-outer-spin-button]:appearance-none [&::-webkit-outer-spin-button]:m-0" type="number" aria-label={`${definition.label} value`} required disabled={disabled}
            min={definition.min} max={definition.max} step="any" value={value} onChange={event => set(event.target.value)} />
        </div>
        <input id={`${id}-${definition.key}`} className="range" type="range" disabled={disabled}
          min={definition.min} max={definition.max} step={definition.step} value={numeric}
          style={{ "--fill": `${fill}%` } as React.CSSProperties} onChange={event => set(event.target.value)} />
        <div className="flex justify-between font-mono text-11 text-ash"><span>{definition.min}</span><span>default {definition.default}</span><span>{definition.max}</span></div>
      </div>;
    })}
    <div className="flex flex-wrap gap-2 justify-between items-center">
      <button type="button" className={btn("outline", "sm")} disabled={disabled || Object.keys(values).length === 0} onClick={() => onChange({})}>Reset to defaults</button>
      <Tag variant="quiet" title="Save to apply. Games running with the included vkBasalt update within a second; other backends, Preview, and adding, removing or disabling effects apply on next launch."><Icon name="about" size={13} />Live with included vkBasalt</Tag>
    </div>
  </div>;
}
