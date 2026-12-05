import { messageOf } from "../../services/errors";
import type { LiveUpdateResult } from "../../types/domain";

/** Sentence appended to a save message after a live update; empty when nothing applies. */
function liveSummary({ games, skipped }: LiveUpdateResult): string {
  const sent = games.length ? ` Live for ${games.join(", ")} if running.` : "";
  const blocked = skipped.map(({ game, reason }) => ` Not live for ${game}: ${reason}`).join("");
  return sent + blocked;
}

/** Runs a live update after a successful save; a failure is reported, never thrown. */
export async function sendLive(update: () => Promise<LiveUpdateResult>): Promise<string> {
  try {
    return liveSummary(await update());
  } catch (error) {
    return ` Not sent to running games: ${messageOf(error)}`;
  }
}
