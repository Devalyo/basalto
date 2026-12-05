import { useState } from "react";

import { btn, deletionPrompt, Drawer, EmptyState, Field, FieldGroup, Hint, Icon, Menu, MenuItem, Message, Page, PageHeader, Row, RowText, RowTitle, Segmented, Switch, Tag } from "../../components/ui";
import { useWorkspaceSafety } from "../../app/WorkspaceSafety";
import { basalto } from "../../services/basalto";
import type { Catalog, Shader } from "../../types/domain";
import type { CatalogMutation } from "../../types/ui";
import { PathPicker, usePicker } from "../library/PathPicker";
import { useLibraryList } from "../library/useLibraryList";
import { starterEffect } from "../library/starterContent";
import { FORMAT_LABEL, FORMAT_OPTIONS, formatForPath, SHADER_EXTENSIONS } from "./formats";

type ShaderForm = {
  name: string;
  path: string;
  format: Shader["format"];
  includePaths: string;
  texturePaths: string;
  depthBuffer: boolean;
  externalTextures: boolean;
  runtimeParameters: boolean;
};

function formFor(shader?: Shader): ShaderForm {
  return {
    name: shader?.name ?? "",
    path: shader?.sourcePath ?? "",
    format: shader?.format ?? "reshadeFx",
    includePaths: shader?.includePaths.join("\n") ?? "",
    texturePaths: shader?.texturePaths.join("\n") ?? "",
    depthBuffer: shader?.requirements.depthBuffer ?? false,
    externalTextures: shader?.requirements.externalTextures ?? false,
    runtimeParameters: shader?.requirements.runtimeParameters ?? false,
  };
}

export function ShadersView({ catalog, mutate }: { catalog: Catalog; mutate: CatalogMutation }) {
  const safety = useWorkspaceSafety();
  const [showHidden, setShowHidden] = useState(false);
  const hidden = new Set(catalog.hiddenShaderIds);
  const listed = showHidden ? catalog.shaders : catalog.shaders.filter((shader) => !hidden.has(shader.id));
  const library = useLibraryList(listed, "shaders");
  const [editing, setEditing] = useState<{ shader?: Shader } | null>(null);

  async function open(shader?: Shader) {
    if (!(await safety.confirmDiscard())) return;
    setEditing({ shader });
  }

  async function close() {
    if (!(await safety.confirmDiscard())) return;
    setEditing(null);
  }

  async function remove(shader: Shader) {
    if (editing?.shader?.id === shader.id && !(await safety.confirmDiscard(false))) return;
    if (!(await safety.confirmAction(deletionPrompt(shader.name, "Basalto’s managed copy is removed. Your original file is not changed.")))) return;
    const removed = await mutate(() => basalto.deleteShader(shader.id), `Deleted ${shader.name}.`);
    if (removed && editing?.shader?.id === shader.id) {
      safety.clearDirty();
      setEditing(null);
    }
  }

  function setHidden(shader: Shader, hide: boolean) {
    void mutate(() => basalto.setShaderHidden(shader.id, hide), hide ? `Hid ${shader.name}.` : `${shader.name} is visible again.`);
  }

  return (
    <div className="flex-1 min-h-0 flex narrow:relative">
      <Page header={
        <PageHeader title="Shaders" count={listed.length}>
          {library.search}
          <button type="button" className={btn("primary")} onClick={() => void open()}><Icon name="plus" size={16} />Import shader</button>
        </PageHeader>
      }>
        {catalog.shaders.length === 0
          ? <EmptyState title="No shaders yet" detail="Import your own ReShade FX, GLSL or LUT files." />
          : listed.length === 0 ? <Hint>Every shader is hidden.</Hint>
          : <div className="grid gap-2">
            {library.items.map((shader) => {
              const included = starterEffect(shader.id);
              const isHidden = hidden.has(shader.id);
              return (
                <Row key={shader.id}>
                  <RowText>
                    <RowTitle>
                      {shader.name}
                      <span className="flex flex-wrap gap-2">
                        {included && <Tag>Included</Tag>}
                        {isHidden && <Tag variant="quiet">Hidden</Tag>}
                        <Tag variant="quiet">{FORMAT_LABEL[shader.format]}</Tag>
                        {shader.requirements.depthBuffer && <Tag variant="quiet">Depth</Tag>}
                        {shader.requirements.externalTextures && <Tag variant="quiet">Textures</Tag>}
                        {shader.requirements.runtimeParameters && <Tag variant="quiet">Parameters</Tag>}
                      </span>
                    </RowTitle>
                    {included ? <Hint as="span">{included.description}</Hint> : <span className="font-mono text-12 text-ash wrap-anywhere">{shader.sourcePath}</span>}
                  </RowText>
                  <Menu label={`More actions for ${shader.name}`}>
                    {included
                      ? <MenuItem aria-label={`${isHidden ? "Show" : "Hide"} ${shader.name}`} onClick={() => setHidden(shader, !isHidden)}>{isHidden ? "Show" : "Hide"}</MenuItem>
                      : <>
                        <MenuItem aria-label={`Edit ${shader.name}`} onClick={() => void open(shader)}>Edit</MenuItem>
                        <MenuItem danger aria-label={`Delete ${shader.name}`} onClick={() => void remove(shader)}>Delete</MenuItem>
                      </>}
                  </Menu>
                </Row>
              );
            })}
          </div>}
        {library.footer}
        {hidden.size > 0 && <button type="button" className={btn("link", "md", "justify-self-start self-start")} aria-pressed={showHidden} onClick={() => setShowHidden((value) => !value)}>
          {showHidden ? `Leave out hidden (${hidden.size})` : `Show hidden (${hidden.size})`}
        </button>}
      </Page>
      {editing && <ShaderDrawer key={editing.shader?.id ?? "new"} shader={editing.shader} mutate={mutate}
        onClose={() => void close()} onSaved={() => setEditing(null)} />}
    </div>
  );
}

function ShaderDrawer({ shader, mutate, onClose, onSaved }: {
  shader?: Shader;
  mutate: CatalogMutation;
  onClose: () => void;
  onSaved: () => void;
}) {
  const safety = useWorkspaceSafety();
  const desktop = basalto.isDesktop();
  const [form, setForm] = useState<ShaderForm>(() => formFor(shader));

  function update(patch: Partial<ShaderForm> | ((current: ShaderForm) => Partial<ShaderForm>)) {
    safety.markDirty();
    setForm((current) => ({ ...current, ...(typeof patch === "function" ? patch(current) : patch) }));
  }

  async function submit(event: React.FormEvent) {
    event.preventDefault();
    const requirements = { depthBuffer: form.depthBuffer, externalTextures: form.externalTextures, runtimeParameters: form.runtimeParameters };
    const details = { name: form.name.trim(), format: form.format, includePaths: parsePaths(form.includePaths), texturePaths: parsePaths(form.texturePaths), requirements };
    const operation = shader
      ? () => basalto.saveShader({ ...shader, ...details })
      : () => basalto.importShader({ ...details, sourcePath: form.path.trim() });
    if (await mutate(operation, `${shader ? "Saved" : "Imported"} ${details.name}.`)) {
      safety.clearDirty();
      onSaved();
    }
  }

  return (
    <Drawer eyebrow="Shaders" title={shader ? "Edit shader" : "Import shader"} onClose={onClose}>
      <form className="flex-1 flex flex-col gap-22 p-24" onSubmit={(event) => void submit(event)}>
        {!desktop && <Message>Browser mode can’t import or save shaders. Open the desktop app to copy files into Basalto’s library.</Message>}
        <Field label="Name">
          <input required maxLength={120} value={form.name} onChange={(event) => update({ name: event.target.value })} placeholder="Colourfulness" />
        </Field>
        <PathPicker label="Source file" required disabled={Boolean(shader)} value={form.path} onChange={(path) => update({ path })} placeholder="/home/user/Shaders/Effect.fx"
          hint={shader ? "The managed copy can’t be replaced; import a new shader instead." : "The file is copied. Include and texture folders stay where they are."}
          pick={!shader && desktop ? () => basalto.pickShaderSource(SHADER_EXTENSIONS) : undefined}
          onPick={(path) => { const format = formatForPath(path); update(format ? { path, format } : { path }); }} />
        <FieldGroup label="Format">
          <Segmented full value={form.format} options={FORMAT_OPTIONS} onChange={(format) => update({ format })} />
        </FieldGroup>
        <FieldGroup label="Requires">
          <div className="grid gap-2">
            <Row surface="raised"><RowText as="span">External textures</RowText><Switch label="Requires external textures" checked={form.externalTextures} onChange={(externalTextures) => update({ externalTextures })} /></Row>
            <Row surface="raised"><RowText as="span">Game depth data</RowText><Switch label="Requires game depth data" checked={form.depthBuffer} onChange={(depthBuffer) => update({ depthBuffer })} /></Row>
            <Row surface="raised"><RowText as="span">Runtime parameters</RowText><Switch label="Requires configurable runtime parameters" checked={form.runtimeParameters} onChange={(runtimeParameters) => update({ runtimeParameters })} /></Row>
          </div>
        </FieldGroup>
        <FolderList label="Include folders" value={form.includePaths} onChange={(includePaths) => update({ includePaths })}
          pick={desktop ? pickFolder : undefined} placeholder="/home/user/reshade-shaders/Shaders"
          onAdd={(path) => update((current) => ({ includePaths: appendPath(current.includePaths, path) }))} />
        <FolderList label="Texture folders" value={form.texturePaths} onChange={(texturePaths) => update({ texturePaths })}
          pick={desktop ? pickFolder : undefined} placeholder="/home/user/reshade-shaders/Textures"
          onAdd={(path) => update((current) => ({ texturePaths: appendPath(current.texturePaths, path), externalTextures: true }))} />
        <div className="flex flex-wrap gap-2 justify-end">
          <button type="submit" className={btn("primary")}>{shader ? "Save changes" : "Import shader"}</button>
        </div>
      </form>
    </Drawer>
  );
}

const pickFolder = () => basalto.pickDirectory();

function FolderList({ label, value, onChange, pick, onAdd, placeholder }: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  pick?: () => Promise<string | null>;
  onAdd: (path: string) => void;
  placeholder: string;
}) {
  const picker = usePicker(pick, onAdd);
  return (
    <FieldGroup label={label}>
      <textarea className="font-mono text-12" rows={2} aria-label={`${label}, one per line`} value={value} onChange={(event) => onChange(event.target.value)} placeholder={placeholder} />
      {picker.browse && <button type="button" className={btn("default", "sm", "justify-self-start self-start")} onClick={() => void picker.browse?.()}><Icon name="folder" size={16} />Add folder</button>}
      {picker.error && <Message tone="error" alert>{picker.error}</Message>}
    </FieldGroup>
  );
}

function parsePaths(value: string): string[] {
  return [...new Set(value.split("\n").map((path) => path.trim()).filter(Boolean))];
}

function appendPath(current: string, path: string): string {
  return parsePaths(`${current}\n${path}`).join("\n");
}
