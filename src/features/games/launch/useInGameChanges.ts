import { useEffect, useState } from "react";

import { basalto } from "../../../services/basalto";
import type { Catalog, Game, InGameChanges, Preset } from "../../../types/domain";
import type { CatalogMutation } from "../../../types/ui";
import { sendLive } from "../../library/liveUpdate";
import type { Enqueue } from "./useNativeQueue";

/**
 * Changes made in the in-game overlay, offered for saving into the preset.
 * Checked when the panel opens, after each launch check (`revision`) and again
 * when Basalto's window regains focus, i.e. coming back from the game.
 */
export function useInGameChanges({ game, preset, catalog, mutate, desktop, revision, enqueue }: {
  game: Game;
  preset: Preset | undefined;
  catalog: Catalog;
  mutate: CatalogMutation;
  desktop: boolean;
  revision: number;
  enqueue: Enqueue;
}) {
  const [inGame, setInGame] = useState<InGameChanges | null>(null);
  const [focused, setFocused] = useState(0);
  useEffect(() => {
    const onFocus = () => setFocused((value) => value + 1);
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);
  useEffect(() => {
    if (!desktop || !preset) { setInGame(null); return; }
    let current = true;
    enqueue(() => basalto.inGameChanges(game.id))
      .then((changes) => { if (current) setInGame(changes); })
      .catch(() => undefined);
    return () => { current = false; };
  }, [game.id, preset, revision, focused]);

  // What the game shows now: a preset chosen in the overlay ("switched"), maybe
  // changed there too, or a new preset made of effects tried in the game.
  const inGameKnown = inGame ? catalog.presets.find((item) => item.id === inGame.preset.id) : undefined;
  const inGameSwitched = inGame !== null && inGame.preset.id !== game.assignedPresetId;
  const inGameEdited = inGame !== null && JSON.stringify(inGameKnown) !== JSON.stringify(inGame.preset);

  async function keepInGame(changes: InGameChanges) {
    let live = "";
    if (await mutate(async () => {
      let saved: Catalog | null = null;
      if (inGameSwitched) saved = await basalto.saveGame({ ...game, assignedPresetId: changes.preset.id });
      if (inGameEdited) saved = await basalto.savePreset(changes.preset);
      await basalto.discardInGameChanges(game.id);
      live = await sendLive(() => inGameEdited ? basalto.applyPresetLive(changes.preset.id) : basalto.applyGameLive(game.id));
      return saved ?? basalto.getCatalog();
    }, () => (inGameSwitched ? `${game.name} now uses ${changes.preset.name}` : `Saved the in-game changes to ${changes.preset.name}`) + `.${live}`)) setInGame(null);
  }

  async function saveInGameAsNew(changes: InGameChanges) {
    const preset = { ...changes.preset, id: crypto.randomUUID(), name: inGameKnown ? `${changes.preset.name} (in game)` : changes.preset.name };
    let live = "";
    if (await mutate(async () => {
      await basalto.savePreset(preset);
      const saved = await basalto.saveGame({ ...game, assignedPresetId: preset.id });
      await basalto.discardInGameChanges(game.id);
      live = await sendLive(() => basalto.applyGameLive(game.id));
      return saved;
    }, () => `Saved ${preset.name} and assigned it to ${game.name}.${live}`)) setInGame(null);
  }

  async function discardInGame() {
    if (await mutate(async () => {
      await basalto.discardInGameChanges(game.id);
      await sendLive(() => basalto.applyGameLive(game.id));
      return basalto.getCatalog();
    }, "Discarded the in-game changes.")) setInGame(null);
  }

  return {
    changes: inGame,
    /** The library's copy of the preset the game shows, if it has one. */
    known: inGameKnown,
    switched: inGameSwitched,
    edited: inGameEdited,
    keep: keepInGame,
    saveAsNew: saveInGameAsNew,
    discard: discardInGame,
  };
}
