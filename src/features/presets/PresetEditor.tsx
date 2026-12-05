import { useState } from "react";

import { btn, EmptyState, Hint, Icon, iconBtn, Label, Menu, MenuItem, Message, pad, PageHeader, RowTitle, StatusTag, Switch, Tag } from "../../components/ui";
import { useWorkspaceSafety } from "../../app/WorkspaceSafety";
import { basalto } from "../../services/basalto";
import { messageOf } from "../../services/errors";
import type { Catalog, Preset, PresetEffect, Shader } from "../../types/domain";
import { presetKey } from "../../types/preview";
import type { CatalogMutation } from "../../types/ui";
import { sendLive } from "../library/liveUpdate";
import { EffectInspector } from "./EffectInspector";
import { presetFromDraft, summary, type Draft } from "./presetDraft";
import { useLiveDraft } from "./useLiveDraft";

/** Full-page preset editor: the ordered effect stack on the left, the selected effect on the right. */
export function PresetEditor({ draft, setDraft, catalog, mutate, onClose, onDelete, onPreview }: {
  draft: Draft;
  setDraft: React.Dispatch<React.SetStateAction<Draft | null>>;
  catalog: Catalog;
  mutate: CatalogMutation;
  onClose: () => void;
  onDelete: (preset: Preset) => void;
  onPreview?: (key: string) => void;
}) {
  const safety = useWorkspaceSafety();
  const [formError, setFormError] = useState<string | null>(null);
  const [picking, setPicking] = useState(draft.effects.length === 0);
  const savedId = draft.id;
  const saved = draft.id ? catalog.presets.find((preset) => preset.id === draft.id) : undefined;
  const selectedIndex = Math.max(0, draft.effects.findIndex((effect) => effect.shaderId === draft.selected));
  const selected = draft.effects[selectedIndex];
  // Hidden shaders aren't offered; effects already in the preset keep working.
  const pickable = catalog.shaders.filter((shader) => !catalog.hiddenShaderIds.includes(shader.id));
  const available = pickable.filter((shader) => !draft.effects.some((effect) => effect.shaderId === shader.id));
  const shaderOf = (id: string) => catalog.shaders.find((shader) => shader.id === id);

  const { liveGames, live } = useLiveDraft(draft, catalog);

  function change(update: (current: Draft) => Draft) {
    safety.markDirty();
    setFormError(null);
    setDraft((current) => current && update(current));
  }

  function updateEffect(shaderId: string, patch: Partial<PresetEffect>) {
    change((current) => ({ ...current, effects: current.effects.map((effect) => effect.shaderId === shaderId ? { ...effect, ...patch } : effect) }));
  }

  function move(index: number, offset: -1 | 1) {
    change((current) => {
      const destination = index + offset;
      if (destination < 0 || destination >= current.effects.length) return current;
      const effects = [...current.effects];
      const [effect] = effects.splice(index, 1);
      if (!effect) return current;
      effects.splice(destination, 0, effect);
      return { ...current, effects };
    });
  }

  function add(shader: Shader) {
    change((current) => ({
      ...current,
      effects: [...current.effects, { shaderId: shader.id, enabled: true, parameters: {} }],
      parameterDrafts: { ...current.parameterDrafts, [shader.id]: "" },
      selected: shader.id,
    }));
    setPicking(false);
  }

  function removeEffect(shaderId: string) {
    change((current) => {
      const effects = current.effects.filter((effect) => effect.shaderId !== shaderId);
      const parameterDrafts = { ...current.parameterDrafts };
      delete parameterDrafts[shaderId];
      return { ...current, effects, parameterDrafts, selected: effects[0]?.shaderId ?? null };
    });
  }

  async function submit(event: React.FormEvent) {
    event.preventDefault();
    setFormError(null);
    let preset: Preset;
    try {
      preset = presetFromDraft(draft, draft.id ?? crypto.randomUUID());
    } catch (error) {
      setFormError(messageOf(error));
      return;
    }
    // A draft update still in flight must not land after the saved preset.
    await live.current.pending;
    live.current.sent = false;
    let liveMessage = "";
    const saved = await mutate(async () => {
      const next = await basalto.savePreset(preset);
      // Games running with the included vkBasalt re-read their config within a second.
      liveMessage = await sendLive(() => basalto.applyPresetLive(preset.id));
      return next;
    }, () => `${draft.id ? "Saved" : "Created"} ${preset.name}.${liveMessage}`);
    if (saved) {
      safety.clearDirty();
      setDraft((current) => current && { ...current, id: preset.id });
    }
  }

  return (
    <form className="flex-1 min-h-0 flex flex-col" onSubmit={(event) => void submit(event)}>
      <PageHeader heading={<>
        <button type="button" className={btn("link")} aria-label="Back to presets" onClick={onClose}>Presets /</button>
        <h1 className="sr-only">{draft.id ? "Edit preset" : "New preset"}</h1>
        <label>
          <span className="sr-only">Preset name</span>
          <input className="w-[min(360px,100%)] min-h-0 py-4 px-0 bg-transparent shadow-[inset_0_-2px_0_var(--color-line)] text-28 font-extrabold font-stretch-125% focus-visible:shadow-[inset_0_-2px_0_var(--color-ember)]" required maxLength={120} value={draft.name} placeholder="Clean and sharp"
            onChange={(event) => { const name = event.target.value; change((current) => ({ ...current, name })); }} />
        </label>
        {safety.dirty && <StatusTag tone="warn">Unsaved</StatusTag>}
      </>}>
        {onPreview && savedId && <button type="button" className={btn()} disabled={safety.dirty} title={safety.dirty ? "Save to preview your changes" : undefined}
          onClick={() => onPreview(presetKey({ kind: "saved", id: savedId }))}><Icon name="preview" size={16} />Preview</button>}
        {liveGames.length > 0 && <Tag variant="quiet" title="Changes show in these games while you edit, if they are running with the included vkBasalt. Leaving without saving puts the saved version back.">Live · {liveGames.map((game) => game.name).join(", ")}</Tag>}
        <button type="submit" className={btn("primary")} disabled={!draft.effects.length}>Save</button>
        {saved && <Menu label={`More actions for ${saved.name}`}>
          <MenuItem danger aria-label={`Delete ${saved.name}`} onClick={() => onDelete(saved)}>Delete</MenuItem>
        </Menu>}
      </PageHeader>
      <div className="flex-1 min-h-0 grid grid-cols-[minmax(340px,440px)_minmax(0,1fr)] compact:grid-cols-[minmax(300px,380px)_minmax(0,1fr)] narrow:grid-cols-1 narrow:overflow-y-auto">
        <section className="pt-28 pr-28 pb-40 pl-32 border-r border-line flex flex-col gap-2 overflow-y-auto narrow:border-r-0 narrow:border-b narrow:overflow-visible phone:overflow-visible" aria-labelledby="editor-effects">
          <div className="flex items-baseline justify-between gap-12 pb-12">
            <Label as="h2" id="editor-effects">Effects · {draft.effects.length}</Label>
            {draft.effects.length > 1 && <Hint as="span">Top runs first</Hint>}
          </div>
          {draft.effects.map((effect, index) => {
            const name = shaderOf(effect.shaderId)?.name ?? "Missing shader";
            const isSelected = index === selectedIndex;
            return (
              <div key={effect.shaderId} className={`relative flex items-center gap-12 min-h-66 py-8 pr-10 pl-14 [&>label]:z-1 ${isSelected ? "bg-block shadow-[inset_0_0_0_2px_var(--color-ember)]" : "bg-raised"}`}>
                <span className={`text-22 leading-none font-extrabold font-stretch-125% min-w-36 ${isSelected ? "text-ember" : "text-ash"}`}>{pad(index + 1)}</span>
                <button type="button" className="grid gap-3 flex-1 min-w-0 text-left cursor-pointer focus-visible:outline-none after:content-[''] after:absolute after:inset-0 focus-visible:after:outline-2 focus-visible:after:outline-ember focus-visible:after:-outline-offset-2" aria-pressed={isSelected}
                  onClick={() => setDraft((current) => current && { ...current, selected: effect.shaderId })}>
                  <RowTitle muted={!effect.enabled}>{name}</RowTitle>
                  <span className="font-mono text-12 text-ash truncate">{summary(effect, draft.parameterDrafts[effect.shaderId])}</span>
                </button>
                <div className="relative z-1 flex items-center gap-2 flex-none">
                  <button type="button" className={iconBtn("sm")} aria-label={`Move ${name} up`} disabled={index === 0} onClick={() => move(index, -1)}><Icon name="up" size={16} /></button>
                  <button type="button" className={iconBtn("sm")} aria-label={`Move ${name} down`} disabled={index === draft.effects.length - 1} onClick={() => move(index, 1)}><Icon name="down" size={16} /></button>
                </div>
                <Switch checked={effect.enabled} label={`${name} enabled`} onChange={(enabled) => updateEffect(effect.shaderId, { enabled })} />
              </div>
            );
          })}
          <button type="button" className={btn("outline", "md", "mt-12")} aria-expanded={picking} onClick={() => setPicking((value) => !value)}>
            <Icon name={picking ? "close" : "plus"} size={16} />{picking ? "Close" : "Add effect"}
          </button>
          {picking && <div className="grid gap-2 mt-10" role="group" aria-label="Available shaders">
            {available.map((shader) => (
              <div className="flex items-center justify-between gap-12 min-h-48 py-6 pr-8 pl-14 bg-surface [&_span]:min-w-0 [&_span]:truncate" key={shader.id}>
                <span>{shader.name}</span>
                <button type="button" className={btn("default", "sm")} aria-label={`Add ${shader.name}`} onClick={() => add(shader)}>Add</button>
              </div>
            ))}
            {!catalog.shaders.length && <Hint>No shaders yet. Import one in Shaders, or use an included preset.</Hint>}
            {catalog.shaders.length > 0 && !pickable.length && <Hint>Every shader is hidden. Show them again in Shaders.</Hint>}
            {pickable.length > 0 && !available.length && <Hint>Every shader is already in this preset.</Hint>}
          </div>}
        </section>
        <section className="pt-28 px-40 pb-40 flex flex-col gap-24 overflow-y-auto min-w-0 *:max-w-[660px] compact:px-28 narrow:overflow-visible phone:overflow-visible" aria-label="Selected effect">
          {formError && <Message tone="error" alert>{formError}</Message>}
          {selected ? <EffectInspector
            index={selectedIndex}
            effect={selected}
            shader={shaderOf(selected.shaderId)}
            parameterText={draft.parameterDrafts[selected.shaderId] ?? ""}
            onParameters={(parameters) => updateEffect(selected.shaderId, { parameters })}
            onParameterText={(text) => change((current) => ({ ...current, parameterDrafts: { ...current.parameterDrafts, [selected.shaderId]: text } }))}
            onRemove={() => removeEffect(selected.shaderId)}
          /> : <EmptyState title="Add an effect" detail="Effects run top to bottom. Select one to adjust it." />}
        </section>
      </div>
    </form>
  );
}
