import { btn, EmptyState, Hint, Icon, Label, Menu, MenuItem, Message, Page, PageHeader } from "../../components/ui";
import type { Catalog, Preset } from "../../types/domain";
import { presetKey } from "../../types/preview";
import { starterEffect, starterPack } from "../library/starterContent";
import type { useLibraryList } from "../library/useLibraryList";

/** The Presets page: the user's presets, then the included ones, which "Use" copies. */
export function PresetList({ catalog, library, desktop, copying, onOpen, onRemove, onUse, onPreview }: {
  catalog: Catalog;
  library: ReturnType<typeof useLibraryList<Preset>>;
  desktop: boolean;
  /** The included preset being copied, if any. */
  copying: string | null;
  onOpen: (preset?: Preset) => void;
  onRemove: (preset: Preset) => void;
  onUse: (templateId: string) => void;
  onPreview?: (key: string) => void;
}) {
  return (
    <Page header={
      <PageHeader title="Presets" count={catalog.presets.length}>
        {library.search}
        <button type="button" className={btn("primary")} onClick={() => onOpen()}><Icon name="plus" size={16} />Create preset</button>
      </PageHeader>
    }>
      <section className="flex flex-col gap-12 min-w-0" aria-labelledby="presets-yours">
        <Label as="h2" id="presets-yours">Yours</Label>
        {catalog.presets.length === 0
          ? <EmptyState title="No presets yet" detail="Use an included preset to get an editable copy, or create one from your shaders." />
          : <div className="grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-2">
            {library.items.map((preset) => (
              <article className="relative flex flex-col gap-12 min-w-0 min-h-184 p-18 bg-surface" key={preset.id}>
                <div className="flex justify-between items-start gap-8">
                  <h3 className="text-19 leading-[1.15] font-extrabold font-stretch-112% wrap-anywhere">{preset.name}</h3>
                  <span className="text-28 leading-none font-extrabold font-stretch-125% text-dim min-w-0" title="Effects">{preset.effects.length}</span>
                </div>
                <ul className="grid gap-3 m-0 p-0 list-none font-mono text-12 text-ash">
                  {preset.effects.map((effect) => (
                    <li key={effect.shaderId} className={effect.enabled ? undefined : "text-dim line-through"}>
                      {catalog.shaders.find((shader) => shader.id === effect.shaderId)?.name ?? "Missing shader"}
                    </li>
                  ))}
                </ul>
                <div className="mt-auto flex flex-wrap gap-2 relative z-1">
                  <button type="button" className={btn("default", "sm")} aria-label={`Edit ${preset.name}`} onClick={() => onOpen(preset)}>Edit</button>
                  {onPreview && <button type="button" className={btn("ghost", "sm")} aria-label={`Preview ${preset.name}`} onClick={() => onPreview(presetKey({ kind: "saved", id: preset.id }))}>Preview</button>}
                  <span className="flex-1" />
                  <Menu label={`More actions for ${preset.name}`}>
                    <MenuItem danger aria-label={`Delete ${preset.name}`} onClick={() => onRemove(preset)}>Delete</MenuItem>
                  </Menu>
                </div>
              </article>
            ))}
          </div>}
        {library.footer}
      </section>
      <section className="flex flex-col gap-12 min-w-0" aria-labelledby="presets-included">
        <div className="flex items-baseline justify-between gap-12">
          <Label as="h2" id="presets-included">Included</Label>
          <Hint as="span">Use makes an editable copy</Hint>
        </div>
        {!desktop && <Message>Open the desktop app to copy included presets.</Message>}
        <div className="grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-2">
          {starterPack.presets.map((template) => (
            <article className="relative flex flex-col gap-12 min-w-0 min-h-184 p-18 bg-surface" key={template.id}>
              <div className="flex justify-between items-start gap-8">
                <h3 className="text-19 leading-[1.15] font-extrabold font-stretch-112% wrap-anywhere">{template.name}</h3>
                <span className="text-28 leading-none font-extrabold font-stretch-125% text-dim min-w-0" title="Effects">{template.shaderIds.length}</span>
              </div>
              <p className="text-ash text-13 leading-[1.45]">{template.description}</p>
              <ul className="grid gap-3 m-0 p-0 list-none font-mono text-12 text-ash">
                {template.shaderIds.map((id) => <li key={id}>{starterEffect(id)?.name ?? id}</li>)}
              </ul>
              <div className="mt-auto flex flex-wrap gap-2 relative z-1">
                <button type="button" className={btn("default", "sm")} aria-label={`Use ${template.name}`} disabled={!desktop || copying !== null}
                  onClick={() => onUse(template.id)}>{copying === template.id ? "Copying…" : "Use"}</button>
                {onPreview && <button type="button" className={btn("ghost", "sm")} aria-label={`Preview ${template.name}`} onClick={() => onPreview(presetKey({ kind: "starter", id: template.id }))}>Preview</button>}
              </div>
            </article>
          ))}
        </div>
      </section>
    </Page>
  );
}
