import { btn, Card, Hint, Message, SplitRow, StatusTag } from "../../../components/ui";
import { IssueList } from "./IssueList";
import { LEVEL_STATUS } from "./levelStatus";
import type { PrepareState } from "./usePreparation";

/** The launch check's result: a status, its issues and one line of advice, never inside a disclosure. */
export function Readiness({ state, onCompare, comparing = false, comparisonOpen = false }: {
  state: PrepareState;
  onCompare?: () => void;
  comparing?: boolean;
  comparisonOpen?: boolean;
}) {
  const compareButton = onCompare && (
    <button type="button" className={btn("link")} disabled={comparing || state.kind === "checking"} onClick={onCompare}>
      {comparing ? "Comparing…" : comparisonOpen ? "Hide comparison" : "Compare backends"}
    </button>
  );
  if (state.kind === "idle") return <Message>{state.reason}</Message>;
  if (state.kind === "checking") return <Card surface="ground" role="status"><StatusTag tone="busy">Checking</StatusTag></Card>;
  if (state.kind === "error") {
    return <Card surface="ground" role="alert">
      <SplitRow><StatusTag tone="bad">Can’t launch</StatusTag>{compareButton}</SplitRow>
      <Hint>{state.message}</Hint>
    </Card>;
  }
  const { compatibility } = state.result;
  const { tone, label, advice } = LEVEL_STATUS[compatibility.level];
  return (
    <Card surface="ground">
      <SplitRow><StatusTag tone={tone}>{label}</StatusTag>{compareButton}</SplitRow>
      {compatibility.issues.length > 0 && <IssueList issues={compatibility.issues} />}
      <Hint>
        {advice}
        Checks requirements, not rendering.
      </Hint>
    </Card>
  );
}
