import { useState } from "react";

import { deletionPrompt } from "../../components/ui";
import { useWorkspaceSafety } from "../../app/WorkspaceSafety";
import { basalto } from "../../services/basalto";
import type { Catalog, Preset } from "../../types/domain";
import type { CatalogMutation } from "../../types/ui";
import { useLibraryList } from "../library/useLibraryList";
import { useStarterContent } from "../library/useStarterContent";
import { draftFor, emptyDraft, type Draft } from "./presetDraft";
import { PresetEditor } from "./PresetEditor";
import { PresetList } from "./PresetList";

/** Presets: the list page, or the editor while a draft is open. The draft and the list's search outlive both. */
export function PresetsView({ catalog, mutate, onPreview }: {
  catalog: Catalog;
  mutate: CatalogMutation;
  onPreview?: (key: string) => void;
}) {
  const safety = useWorkspaceSafety();
  const library = useLibraryList(catalog.presets, "presets");
  const starter = useStarterContent(catalog, mutate);
  const desktop = basalto.isDesktop();
  const [draft, setDraft] = useState<Draft | null>(null);

  async function open(preset?: Preset) {
    if (!(await safety.confirmDiscard())) return;
    setDraft(preset ? draftFor(preset) : emptyDraft());
  }

  async function close() {
    if (!(await safety.confirmDiscard())) return;
    setDraft(null);
  }

  async function remove(preset: Preset) {
    if (draft?.id === preset.id && !(await safety.confirmDiscard(false))) return;
    if (!(await safety.confirmAction(deletionPrompt(preset.name, "Its effect order and settings are removed. Shaders stay in your library.")))) return;
    const removed = await mutate(() => basalto.deletePreset(preset.id), `Deleted ${preset.name}.`);
    if (removed && draft?.id === preset.id) {
      safety.clearDirty();
      setDraft(null);
    }
  }

  async function copyTemplate(templateId: string) {
    const created = await starter.add(templateId);
    if (created) setDraft(draftFor(created));
  }

  if (draft) {
    return <PresetEditor draft={draft} setDraft={setDraft} catalog={catalog} mutate={mutate}
      onClose={() => void close()} onDelete={(preset) => void remove(preset)} onPreview={onPreview} />;
  }

  return <PresetList catalog={catalog} library={library} desktop={desktop} copying={starter.pending}
    onOpen={(preset) => void open(preset)} onRemove={(preset) => void remove(preset)} onUse={(templateId) => void copyTemplate(templateId)} onPreview={onPreview} />;
}
