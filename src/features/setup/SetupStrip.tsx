import { Label, pad, statusClass } from "../../components/ui";
import type { BackendDescriptor, Catalog } from "../../types/domain";

export type SetupStepId = "backend" | "preset" | "game" | "assign";
type SetupStep = { id: SetupStepId; label: string; done: boolean };

/** First-run progress derived from the catalog; it never blocks other work and disappears once complete. */
export function setupSteps(catalog: Catalog, backends: BackendDescriptor[]): SetupStep[] {
  const presetIds = new Set(catalog.presets.map((preset) => preset.id));
  return [
    { id: "backend", label: "Enable a backend", done: backends.some((backend) => backend.availability.status === "available") },
    { id: "preset", label: "Choose a preset", done: catalog.presets.length > 0 },
    { id: "game", label: "Add a game", done: catalog.games.length > 0 },
    { id: "assign", label: "Assign a preset", done: catalog.games.some((game) => game.assignedPresetId !== null && presetIds.has(game.assignedPresetId)) },
  ];
}

export function SetupStrip({ steps, onStep }: { steps: SetupStep[]; onStep: (id: SetupStepId) => void }) {
  return (
    <section className="grid grid-cols-[repeat(auto-fit,minmax(190px,1fr))] gap-2 phone:grid-cols-1" aria-label="Setup">
      {steps.map((step, index) => step.done ? (
        <div className="flex items-center gap-12 min-h-64 py-12 px-16 border-0 bg-surface text-left text-ash font-medium" key={step.id}>
          <span className="text-22 leading-none font-extrabold font-stretch-125% text-dim min-w-36">{pad(index + 1)}</span>
          <span className="grid gap-3 min-w-0"><span>{step.label}</span><span className={statusClass("ok")}>Done</span></span>
        </div>
      ) : (
        <button type="button" className="flex items-center gap-12 min-h-64 py-12 px-16 border-0 bg-surface text-left enabled:hover:bg-raised text-fg font-semibold" key={step.id} onClick={() => onStep(step.id)}>
          <span className="text-22 leading-none font-extrabold font-stretch-125% text-ember min-w-36">{pad(index + 1)}</span>
          <span className="grid gap-3 min-w-0"><span>{step.label}</span><Label>Start</Label></span>
        </button>
      ))}
    </section>
  );
}
