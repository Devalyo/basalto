import { useState } from "react";

import { basalto } from "../../services/basalto";
import type { Catalog, Preset } from "../../types/domain";
import type { CatalogMutation } from "../../types/ui";
import { useWorkspaceSafety } from "../../app/WorkspaceSafety";

/** Re-verifies the included effects (templateId null; the app also does this at startup)
 * or creates an editable copy of an included preset. Failures are reported once, by the
 * shared mutation toast. */
export function useStarterContent(catalog: Catalog, mutate: CatalogMutation) {
  const safety = useWorkspaceSafety();
  const [pending, setPending] = useState<string | null>(null);

  async function add(templateId: string | null): Promise<Preset | undefined> {
    if (templateId && !(await safety.confirmDiscard(false))) return undefined;
    setPending(templateId ?? "effects");
    let created: Preset | undefined;
    try {
      const success = await mutate(async () => {
        const next = await basalto.addStarterContent(templateId);
        if (templateId) created = next.presets.find((preset) => !catalog.presets.some((existing) => existing.id === preset.id));
        return next;
      }, templateId ? "Created an editable copy." : "Included effects verified.");
      if (success && created) {
        safety.clearDirty();
        return created;
      }
      return undefined;
    } finally {
      setPending(null);
    }
  }

  return { pending, add };
}
