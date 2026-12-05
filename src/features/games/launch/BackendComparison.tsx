import { useState } from "react";

import { useWorkspaceSafety } from "../../../app/WorkspaceSafety";
import { Hint, Row, RowText, RowTitle, StatusTag, type Tone } from "../../../components/ui";
import { basalto } from "../../../services/basalto";
import { messageOf } from "../../../services/errors";
import type { BackendDescriptor, CompatibilityResult, Game, Preset } from "../../../types/domain";
import { LEVEL_STATUS } from "./levelStatus";
import type { Enqueue } from "./useNativeQueue";

type Comparison = Record<string, { status: "ready"; result: CompatibilityResult } | { status: "error"; message: string }>;

/** Asks every backend how it would handle the game's preset; `compare` again hides the answers. */
export function useBackendComparison({ game, preset, backends, enqueue, onError }: {
  game: Game;
  preset: Preset | undefined;
  backends: BackendDescriptor[];
  enqueue: Enqueue;
  onError: (message: string) => void;
}) {
  const safety = useWorkspaceSafety();
  const [comparison, setComparison] = useState<Comparison | null>(null);
  const [comparing, setComparing] = useState(false);

  async function compare() {
    if (comparison) { setComparison(null); return; }
    if (!preset) return;
    setComparing(true);
    try {
      // One workspace lock for the whole row, so nothing else can start a native check meanwhile.
      setComparison(await enqueue(() => safety.run(async () => {
        const entries: Comparison = {};
        for (const backend of backends) {
          try {
            entries[backend.id] = { status: "ready", result: await basalto.evaluateCompatibility(game.id, preset.id, backend.id) };
          } catch (cause) {
            entries[backend.id] = { status: "error", message: messageOf(cause) };
          }
        }
        return entries;
      })));
    } catch (cause) {
      onError(messageOf(cause));
    } finally {
      setComparing(false);
    }
  }

  return { comparison, comparing, compare, reset: () => setComparison(null) };
}

export function BackendComparison({ backends, comparison }: { backends: BackendDescriptor[]; comparison: Comparison }) {
  return (
    <div className="grid gap-2" role="group" aria-label="Backend comparison">
      {backends.map((backend) => {
        const entry = comparison[backend.id];
        const unavailable = backend.availability.status === "unavailable";
        const status: { tone: Tone; label: string } = unavailable ? { tone: "off", label: "Unavailable" }
          : entry?.status === "ready" ? LEVEL_STATUS[entry.result.level] : { tone: "bad", label: "Error" };
        const detail = backend.availability.status === "unavailable" ? backend.availability.reason
          : entry?.status === "error" ? entry.message
            : entry?.status === "ready" ? entry.result.issues.map((issue) => issue.message).join(" ") : "";
        return (
          <Row surface="raised" key={backend.id}>
            <RowText>
              <RowTitle>{backend.name}</RowTitle>
              {detail && <Hint as="span">{detail}</Hint>}
            </RowText>
            <StatusTag tone={status.tone}>{status.label}</StatusTag>
          </Row>
        );
      })}
    </div>
  );
}
