import { btn, Field, Hint, Message } from "../../components/ui";
import { useWorkspaceSafety } from "../../app/WorkspaceSafety";
import { basalto } from "../../services/basalto";
import type { BackendDescriptor, Catalog, Game } from "../../types/domain";
import { previewActive } from "../../types/preview";
import type { CatalogMutation } from "../../types/ui";
import { sendLive } from "../library/liveUpdate";
import { BackendComparison, useBackendComparison } from "./launch/BackendComparison";
import { LaunchActions } from "./launch/LaunchActions";
import { LaunchResult } from "./launch/LaunchResult";
import { PlanSummary } from "./launch/PlanSummary";
import { Readiness } from "./launch/Readiness";
import { useInGameChanges } from "./launch/useInGameChanges";
import { useLaunch } from "./launch/useLaunch";
import { useNativeQueue } from "./launch/useNativeQueue";
import { usePreparation } from "./launch/usePreparation";

/**
 * The Launch tab of a game: its preset and backend, the read-only launch check,
 * what the launch will change and one launch action. Each concern is a hook or
 * a component in ./launch; this component wires them and lays them out.
 */
export function LaunchPanel({ game, catalog, backends, mutate }: {
  game: Game;
  catalog: Catalog;
  backends: BackendDescriptor[];
  mutate: CatalogMutation;
}) {
  const safety = useWorkspaceSafety();
  const desktop = basalto.isDesktop();
  const preset = catalog.presets.find((item) => item.id === game.assignedPresetId);
  const preferenceId = game.backendPreference.kind === "specific" ? game.backendPreference.backendId : "";
  const previewRunning = previewActive(safety.preview);

  const idleReason = !desktop ? "Open the desktop app to check and launch."
    : !preset ? (game.assignedPresetId ? "The assigned preset no longer exists. Choose another." : "Choose a preset to launch.")
      : previewRunning ? "Stop the preview to launch." : null;

  // One queue for every native check of this panel. The hooks are called in the
  // order their effects must run: the launch check is queued before the in-game
  // check. A new launch check drops the previous launch result and comparison;
  // `onStart` runs in an effect, after the hooks below have returned their resets.
  const enqueue = useNativeQueue();
  const { state, revision, recheck } = usePreparation({
    game, preset, preferenceId, idleReason, enqueue, onStart: () => { resetLaunch(); resetComparison(); },
  });
  const { changes: inGame, known: inGameKnown, switched: inGameSwitched, edited: inGameEdited, keep: keepInGame, saveAsNew: saveInGameAsNew, discard: discardInGame } =
    useInGameChanges({ game, preset, catalog, mutate, desktop, revision, enqueue });
  const { launching, launched, exitStatus, error: launchError, setError: setLaunchError, launch, reset: resetLaunch } = useLaunch({ game, preset, state, enqueue });
  const { comparison, comparing, compare, reset: resetComparison } = useBackendComparison({ game, preset, backends, enqueue, onError: setLaunchError });
  // The overlay belongs to the backend the plan resolved to, which reports it.
  const overlay = state.kind === "ready"
    ? backends.find((backend) => backend.id === state.result.execution.backendId)?.inGameOverlay ?? null
    : null;

  const backendName = (id: string) => backends.find((backend) => backend.id === id)?.name ?? id;
  const busy = launching || state.kind === "checking" || comparing;

  return <>
    <div className="flex-1 flex flex-col gap-22 p-24">
      {launched && <LaunchResult result={launched} status={exitStatus} backendName={backendName(launched.backendId)} />}
      {launchError && <Message tone="error" alert>{launchError}</Message>}
      {inGame && <Message>
        <strong>Changed in game:</strong> {inGame.summary.join(" · ")}
        <span className="flex flex-wrap items-center gap-2">
          {inGameKnown && <button type="button" className={btn("primary", "sm")} disabled={busy} onClick={() => void keepInGame(inGame)}>
            {!inGameSwitched ? "Save to preset" : inGameEdited ? `Use and save ${inGame.preset.name}` : `Use ${inGame.preset.name}`}
          </button>}
          <button type="button" className={btn(inGameKnown ? "default" : "primary", "sm")} disabled={busy} onClick={() => void saveInGameAsNew(inGame)}>Save as new preset</button>
          <button type="button" className={btn("default", "sm")} disabled={busy} onClick={() => void discardInGame()}>Discard</button>
        </span>
      </Message>}
      <Field label="Preset">
        <select value={game.assignedPresetId ?? ""} disabled={busy} onChange={(event) => {
          const next = catalog.presets.find((item) => item.id === event.target.value);
          let live = "";
          void mutate(async () => {
            const saved = await basalto.saveGame({ ...game, assignedPresetId: next?.id ?? null });
            live = await sendLive(() => basalto.applyGameLive(game.id));
            return saved;
          }, () => (next ? `${game.name} now uses ${next.name}.` : `Removed the preset from ${game.name}.`) + live);
        }}>
          <option value="">None</option>
          {game.assignedPresetId && !preset && <option value={game.assignedPresetId}>Missing preset</option>}
          {catalog.presets.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}
        </select>
      </Field>
      <Field label="Backend" hint={state.kind === "ready" ? `Resolves to ${backendName(state.result.execution.backendId)}` : undefined}>
        <select value={preferenceId} disabled={busy} onChange={(event) => {
          const id = event.target.value;
          void mutate(() => basalto.saveGame({ ...game, backendPreference: id ? { kind: "specific", backendId: id } : { kind: "automatic" } }),
            `${game.name} uses ${id ? backendName(id) : "automatic backend selection"}.`);
        }}>
          <option value="">Automatic</option>
          {/* A choice saved for a backend Basalto no longer has stays visible until changed. */}
          {preferenceId && !backends.some((backend) => backend.id === preferenceId) && <option value={preferenceId}>{preferenceId} · not found</option>}
          {backends.map((backend) => (
            <option key={backend.id} value={backend.id}>{backend.name}{backend.availability.status === "unavailable" ? " · unavailable" : ""}</option>
          ))}
        </select>
      </Field>

      <Readiness state={state} onCompare={desktop && preset && !previewRunning ? () => void compare() : undefined}
        comparing={comparing} comparisonOpen={comparison !== null} />
      {comparison && <BackendComparison backends={backends} comparison={comparison} />}
      {state.kind === "ready" && <PlanSummary result={state.result} backendName={backendName(state.result.execution.backendId)} />}
      {overlay && <Hint>Press {overlay.toggleKey} in the game for the Basalto overlay: switch presets, try effects from your library and adjust values with the arrow keys and Space. Changes made there show up here to save.</Hint>}
    </div>
    <div className="sticky bottom-0 grid gap-10 pt-16 px-24 pb-24 bg-surface">
      <LaunchActions state={state} launched={Boolean(launched)} launching={launching}
        onLaunch={(allowPartial) => void launch(allowPartial)} onRecheck={recheck} />
    </div>
  </>;
}
