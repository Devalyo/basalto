import { Card, DetailList, Hint, Label, SplitRow, StatusTag } from "../../../components/ui";
import type { ApplyResult, LaunchStatus } from "../../../types/domain";
import { IssueList } from "./IssueList";

/** An exit sooner than this after launch is reported as a probable failure to start. */
const EARLY_EXIT_MS = 10000;

export function formatElapsed(ms: number): string {
  if (ms < 1000) return `${(ms / 1000).toFixed(1)} s`;
  const seconds = Math.round(ms / 1000);
  return seconds < 60 ? `${seconds} s` : `${Math.floor(seconds / 60)} min ${seconds % 60} s`;
}

export function LaunchResult({ result, status, backendName }: { result: ApplyResult; status: LaunchStatus | null; backendName: string }) {
  const exit = status?.kind === "exited" ? status : null;
  const failed = exit !== null && (exit.elapsedMs < EARLY_EXIT_MS || exit.code !== 0);
  return (
    <Card surface="raised" role="status">
      <SplitRow>
        {exit ? <StatusTag tone={failed ? "bad" : "off"}>Exited</StatusTag> : <StatusTag tone="ok">Process started</StatusTag>}
        <Label>PID {result.processId}</Label>
      </SplitRow>
      {exit
        ? <Hint>
            The game exited {formatElapsed(exit.elapsedMs)} after starting with {backendName}, {exit.code !== null ? `with code ${exit.code}` : `stopped by signal ${exit.signal}`}.
            {failed && " It may not have started: the error log below can say why."}
          </Hint>
        : <Hint>Started with {backendName}. This doesn’t confirm the game opened or effects rendered.</Hint>}
      {result.compatibility.issues.length > 0 && <IssueList issues={result.compatibility.issues} />}
      <details className="disclosure">
        <summary>Logs</summary>
        <DetailList disclosureBody>
          <dt>Output</dt><dd><code>{result.stdoutLogPath}</code></dd>
          <dt>Errors</dt><dd><code>{result.stderrLogPath}</code></dd>
        </DetailList>
      </details>
    </Card>
  );
}
