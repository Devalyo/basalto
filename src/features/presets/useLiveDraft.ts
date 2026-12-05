import { useEffect, useRef } from "react";

import { useWorkspaceSafety } from "../../app/WorkspaceSafety";
import { basalto } from "../../services/basalto";
import type { Catalog, Preset } from "../../types/domain";
import { presetFromDraft, type Draft } from "./presetDraft";

/**
 * Live editing of a saved preset. Returns the games it is assigned to and
 * `live`, the state of the updates sent to them: `pending` resolves once none
 * is in flight, `sent` says whether the saved preset must be put back.
 */
export function useLiveDraft(draft: Draft, catalog: Catalog) {
  const safety = useWorkspaceSafety();
  // Games this saved preset is assigned to; while editing, changes are sent to them
  // live (vkBasalt picks them up if the game is running) and undone on discard.
  const liveGames = draft.id ? catalog.games.filter((game) => game.assignedPresetId === draft.id) : [];
  const live = useRef({ pending: Promise.resolve() as Promise<unknown>, sent: false });
  const savedId = draft.id;
  useEffect(() => {
    if (!savedId || liveGames.length === 0 || !safety.dirty) return;
    let preset: Preset;
    try { preset = presetFromDraft(draft, savedId); } catch { return; }
    const timer = setTimeout(() => {
      live.current.sent = true;
      live.current.pending = live.current.pending.then(() => basalto.applyPresetDraftLive(preset)).catch(() => undefined);
    }, 250);
    return () => clearTimeout(timer);
    // Only content changes are sent, not every render.
  }, [draft.effects, draft.parameterDrafts]);
  useEffect(() => () => {
    if (live.current.sent && savedId) void live.current.pending.then(() => basalto.applyPresetLive(savedId)).catch(() => undefined);
  }, [savedId]);

  return { liveGames, live };
}
