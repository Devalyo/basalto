import { useState } from "react";

import { btn, deletionPrompt, Field, FieldGroup, Segmented } from "../../components/ui";
import { useWorkspaceSafety } from "../../app/WorkspaceSafety";
import { basalto } from "../../services/basalto";
import type { Game } from "../../types/domain";
import type { CatalogMutation } from "../../types/ui";
import { PathPicker } from "../library/PathPicker";
import { ENVIRONMENT_OPTIONS, GRAPHICS_OPTIONS } from "./labels";

type GameFormState = {
  name: string;
  program: string;
  arguments: string;
  workingDirectory: string;
  executionKind: Game["executionEnvironment"]["kind"];
  runtime: string;
  prefix: string;
  graphicsApi: Game["graphicsApi"];
};

function formFor(game?: Game): GameFormState {
  return {
    name: game?.name ?? "",
    program: game?.launchTarget.program ?? "",
    arguments: game?.launchTarget.arguments.join("\n") ?? "",
    workingDirectory: game?.launchTarget.workingDirectory ?? "",
    executionKind: game?.executionEnvironment.kind ?? "native",
    runtime: game?.executionEnvironment.kind === "compatibilityLayer" ? game.executionEnvironment.runtime : "",
    prefix: game?.executionEnvironment.kind === "compatibilityLayer" ? game.executionEnvironment.prefix ?? "" : "",
    graphicsApi: game?.graphicsApi ?? "unknown",
  };
}

/** Registers a new game or edits an existing one. Preset and backend are chosen in the Launch tab. */
export function GameForm({ game, mutate, onSaved, onDeleted }: {
  game?: Game;
  mutate: CatalogMutation;
  onSaved: (id: string) => void;
  onDeleted?: () => void;
}) {
  const safety = useWorkspaceSafety();
  const desktop = basalto.isDesktop();
  const [form, setForm] = useState<GameFormState>(() => formFor(game));

  function update(patch: Partial<GameFormState>) {
    safety.markDirty();
    setForm((current) => ({ ...current, ...patch }));
  }

  async function submit(event: React.FormEvent) {
    event.preventDefault();
    const saved: Game = {
      id: game?.id ?? crypto.randomUUID(),
      name: form.name.trim(),
      launchTarget: {
        kind: "command",
        program: form.program.trim(),
        arguments: form.arguments.split("\n").map((argument) => argument.trim()).filter(Boolean),
        workingDirectory: form.workingDirectory.trim() || null,
      },
      executionEnvironment: form.executionKind === "compatibilityLayer"
        ? { kind: "compatibilityLayer", runtime: form.runtime.trim(), prefix: form.prefix.trim() || null }
        : { kind: form.executionKind },
      graphicsApi: form.graphicsApi,
      backendPreference: game?.backendPreference ?? { kind: "automatic" },
      assignedPresetId: game?.assignedPresetId ?? null,
    };
    if (await mutate(() => basalto.saveGame(saved), `${game ? "Saved" : "Added"} ${saved.name}.`)) {
      safety.clearDirty();
      onSaved(saved.id);
    }
  }

  async function remove() {
    if (!game) return;
    if (!(await safety.confirmAction(deletionPrompt(game.name, "Its registration is removed from your library. Game files are not touched.")))) return;
    if (await mutate(() => basalto.deleteGame(game.id), `Removed ${game.name}.`)) {
      safety.clearDirty();
      onDeleted?.();
    }
  }

  return (
    <form className="flex-1 flex flex-col gap-22 p-24" onSubmit={(event) => void submit(event)}>
      <Field label="Name">
        <input required maxLength={120} value={form.name} onChange={(event) => update({ name: event.target.value })} placeholder="Game name" />
      </Field>
      <PathPicker label="Executable or command" required value={form.program} onChange={(program) => update({ program })} placeholder="/usr/bin/vkcube"
        pick={desktop ? () => basalto.pickLaunchProgram() : undefined} />
      <FieldGroup label="Environment">
        <Segmented full value={form.executionKind} options={ENVIRONMENT_OPTIONS} onChange={(executionKind) => update({ executionKind })} />
      </FieldGroup>
      {form.executionKind === "compatibilityLayer" && <>
        <Field label="Runtime">
          <input required maxLength={120} value={form.runtime} onChange={(event) => update({ runtime: event.target.value })} placeholder="Wine" />
        </Field>
        <PathPicker label="Prefix" value={form.prefix} onChange={(prefix) => update({ prefix })} placeholder="Optional"
          pick={desktop ? () => basalto.pickDirectory() : undefined} />
      </>}
      <FieldGroup label="Graphics API">
        <Segmented full value={form.graphicsApi} options={GRAPHICS_OPTIONS} onChange={(graphicsApi) => update({ graphicsApi })} />
      </FieldGroup>
      <Field label="Arguments" hint="One per line.">
        <textarea className="font-mono text-12" rows={3} value={form.arguments} onChange={(event) => update({ arguments: event.target.value })} placeholder={"--example\nvalue with spaces"} />
      </Field>
      <PathPicker label="Working directory" value={form.workingDirectory} onChange={(workingDirectory) => update({ workingDirectory })} placeholder="Optional"
        pick={desktop ? () => basalto.pickDirectory() : undefined} />
      <div className="flex flex-wrap gap-2 justify-end">
        {game && <button type="button" className={btn("danger")} aria-label={`Delete ${game.name}`} onClick={() => void remove()}>Delete</button>}
        <span className="flex-1" />
        <button type="submit" className={btn("primary")}>{game ? "Save changes" : "Save game"}</button>
      </div>
    </form>
  );
}
