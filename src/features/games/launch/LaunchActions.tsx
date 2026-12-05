import { btn, Icon } from "../../../components/ui";
import type { PrepareState } from "./usePreparation";

/** The panel's one action: launch, launch with warnings, or check again after a launch or a failed check. */
export function LaunchActions({ state, launched, launching, onLaunch, onRecheck }: {
  state: PrepareState;
  launched: boolean;
  launching: boolean;
  onLaunch: (allowPartial: boolean) => void;
  onRecheck: () => void;
}) {
  if (launched || state.kind === "error") {
    return <button type="button" className={btn("default", "md", "w-full")} disabled={launching} onClick={onRecheck}><Icon name="refresh" size={16} />Check again</button>;
  }
  if (state.kind !== "ready") return null;
  const level = state.result.compatibility.level;
  if (level === "unsupported") return null;
  if (level === "partial") {
    return <button type="button" className={btn("warn", "lg", "w-full")} disabled={launching} onClick={() => onLaunch(true)}>
      <Icon name="play" size={16} />{launching ? "Launching…" : "Launch with warnings"}
    </button>;
  }
  return <button type="button" className={btn("primary", "lg", "w-full")} disabled={launching} onClick={() => onLaunch(false)}>
    <Icon name="play" size={16} />{launching ? "Launching…" : "Launch"}
  </button>;
}
