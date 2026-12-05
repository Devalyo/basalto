import { useEffect, useRef, useState } from "react";

import { useWorkspaceSafety } from "../../../app/WorkspaceSafety";
import { basalto } from "../../../services/basalto";
import { messageOf } from "../../../services/errors";
import type { Game, PreparationResult, Preset } from "../../../types/domain";
import type { Enqueue } from "./useNativeQueue";

export type PrepareState =
  | { kind: "idle"; reason: string }
  | { kind: "checking" }
  | { kind: "error"; message: string }
  | { kind: "ready"; result: PreparationResult };

/**
 * The read-only launch check. It runs when the panel opens, whenever the game,
 * its preset or its backend choice changes, and on `recheck`. `idleReason` says
 * why there is nothing to check; `onStart` runs before each check, so the panel
 * can drop what belonged to the previous one.
 */
export function usePreparation({ game, preset, preferenceId, idleReason, enqueue, onStart }: {
  game: Game;
  preset: Preset | undefined;
  /** Not sent: the core reads the saved preference. A change only starts a new check. */
  preferenceId: string;
  idleReason: string | null;
  enqueue: Enqueue;
  onStart: () => void;
}) {
  const safety = useWorkspaceSafety();
  const [state, setState] = useState<PrepareState>({ kind: "checking" });
  const [revision, setRevision] = useState(0);
  const generation = useRef(0);

  useEffect(() => {
    const current = ++generation.current;
    onStart();
    if (idleReason || !preset) {
      setState({ kind: "idle", reason: idleReason ?? "" });
      return;
    }
    setState({ kind: "checking" });
    enqueue(() => safety.run(() => basalto.preparePreset(game.id, preset.id)))
      .then((result) => { if (current === generation.current) setState({ kind: "ready", result }); })
      .catch((cause) => { if (current === generation.current) setState({ kind: "error", message: messageOf(cause) }); });
  }, [game.id, preset, preferenceId, idleReason, revision]);

  return { state, revision, recheck: () => setRevision((value) => value + 1) };
}
