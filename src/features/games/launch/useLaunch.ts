import { useEffect, useState } from "react";

import { useWorkspaceSafety } from "../../../app/WorkspaceSafety";
import { basalto } from "../../../services/basalto";
import { messageOf } from "../../../services/errors";
import type { ApplyResult, Game, LaunchStatus, Preset } from "../../../types/domain";
import type { Enqueue } from "./useNativeQueue";
import type { PrepareState } from "./usePreparation";

/** When the Launch panel asks whether the game already exited, in ms after launch. */
const EXIT_CHECKS_MS = [1500, 4000, 10000];

/** Launching the checked plan, the process it started and whether that process already exited. */
export function useLaunch({ game, preset, state, enqueue }: {
  game: Game;
  preset: Preset | undefined;
  state: PrepareState;
  enqueue: Enqueue;
}) {
  const safety = useWorkspaceSafety();
  const [launching, setLaunching] = useState(false);
  const [launched, setLaunched] = useState<ApplyResult | null>(null);
  const [exitStatus, setExitStatus] = useState<LaunchStatus | null>(null);
  const [launchError, setLaunchError] = useState<string | null>(null);

  // A game that exits right after starting is reported; later exits are not watched.
  useEffect(() => {
    if (!launched) return;
    let cancelled = false;
    const timers = EXIT_CHECKS_MS.map((delay) => window.setTimeout(() => {
      basalto.launchStatus(launched.processId).then((next) => {
        if (!cancelled) setExitStatus((current) => current?.kind === "exited" ? current : next);
      }).catch(() => undefined); // informative only; the launch already succeeded
    }, delay));
    return () => {
      cancelled = true;
      timers.forEach((timer) => window.clearTimeout(timer));
    };
  }, [launched]);

  async function launch(allowPartial: boolean) {
    if (state.kind !== "ready" || !preset || launching || launched) return;
    const level = state.result.compatibility.level;
    if (level === "unsupported" || (level === "partial" && !allowPartial)) return;
    setLaunching(true);
    setLaunchError(null);
    try {
      setLaunched(await enqueue(() => safety.run(() => basalto.applyPreset(game.id, preset.id, state.result.execution.backendId, allowPartial))));
    } catch (cause) {
      setLaunchError(messageOf(cause));
    } finally {
      setLaunching(false);
    }
  }

  /** Forgets the last launch and its error; a new check starts without them. */
  function reset() {
    setLaunched(null);
    setExitStatus(null);
    setLaunchError(null);
  }

  return { launching, launched, exitStatus, error: launchError, setError: setLaunchError, launch, reset };
}
