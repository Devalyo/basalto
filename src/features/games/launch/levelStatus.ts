import type { Tone } from "../../../components/ui";
import type { CompatibilityResult } from "../../../types/domain";

/** How a compatibility level is shown: the tone and word of its status, and what to do about it. */
export const LEVEL_STATUS: Record<CompatibilityResult["level"], { tone: Tone; label: string; advice: string }> = {
  supported: { tone: "ok", label: "Ready", advice: "Requirements met. " },
  partial: { tone: "warn", label: "Partial", advice: "Launching needs your explicit OK. " },
  unsupported: { tone: "bad", label: "Blocked", advice: "Change the preset or backend. " },
};
