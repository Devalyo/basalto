import { btn, Field, Hint, Icon, Label, Message, pad, Tag } from "../../components/ui";
import type { PresetEffect, Shader } from "../../types/domain";
import { starterEffect } from "../library/starterContent";
import { FORMAT_LABEL } from "../shaders/formats";
import { EffectControls } from "./EffectControls";

/** The selected effect of a preset: what it is, its controls, and its removal. */
export function EffectInspector({ index, effect, shader, parameterText, onParameters, onParameterText, onRemove }: {
  index: number;
  effect: PresetEffect;
  shader?: Shader;
  parameterText: string;
  onParameters: (parameters: PresetEffect["parameters"]) => void;
  onParameterText: (text: string) => void;
  onRemove: () => void;
}) {
  const included = starterEffect(effect.shaderId);
  return <>
    <div className="flex flex-col gap-12 min-w-0">
      <Label>{pad(index + 1)} / Selected</Label>
      <h2 className="text-30 leading-[1.02] font-extrabold font-stretch-125% tracking-[-0.005em]">{shader?.name ?? "Missing shader"}</h2>
      {included ? <Hint>{included.description}</Hint>
        : shader ? <><div className="flex flex-wrap gap-2"><Tag variant="quiet">{FORMAT_LABEL[shader.format]}</Tag></div><span className="font-mono text-12 text-ash wrap-anywhere">{shader.sourcePath}</span></>
          : <Message tone="error">This shader is no longer in your library. Remove it from the preset.</Message>}
    </div>
    {included?.parameters.length ? (
      <EffectControls definitions={included.parameters} values={effect.parameters} disabled={!effect.enabled} onChange={onParameters} />
    ) : included ? (
      <div className="flex flex-wrap gap-2"><Tag variant="quiet">Fixed strength</Tag></div>
    ) : shader && (
      <Field label="Parameters" hint={<>One <code>name=value</code> per line; empty uses shader defaults. Overrides on imported shaders aren’t mapped yet and will block launch.</>}>
        <textarea className="font-mono text-12" rows={4} value={parameterText} onChange={(event) => onParameterText(event.target.value)} placeholder={'strength=0.75\nenabled=true'} />
      </Field>
    )}
    <div>
      <button type="button" className={btn("ghost")} onClick={onRemove}><Icon name="trash" size={16} />Remove from preset</button>
    </div>
  </>;
}
