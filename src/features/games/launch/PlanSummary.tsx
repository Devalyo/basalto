import { Card, DetailList, DisclosureBody, Hint, Label, Notice, plural, SplitRow } from "../../../components/ui";
import type { PreparationResult } from "../../../types/domain";
import { IssueList } from "./IssueList";

/** What launching will change: the files written and copied, always visible, and the full plan on demand. */
export function PlanSummary({ result, backendName }: { result: PreparationResult; backendName: string }) {
  const { execution, compatibility } = result;
  const destinations = [
    ...execution.generatedFiles.map((file) => ({ path: file.path, temporary: false })),
    ...execution.fileCopies.map((file) => ({ path: file.destination, temporary: file.lifetime === "untilExit" })),
  ];
  return (
    <Card surface="raised">
      <SplitRow>
        <Label>Changes</Label>
        <Hint as="span">{plural(execution.generatedFiles.length, "file")} written · {execution.fileCopies.length} copied</Hint>
      </SplitRow>
      {destinations.length > 0
        ? <ul className="grid gap-4 m-0 p-0 list-none [&_li]:font-mono [&_li]:text-12 [&_li]:text-fg-2 [&_li]:wrap-anywhere">{destinations.map(({ path, temporary }) => <li key={path}>{path}{temporary && <Hint as="span"> · removed when the game exits</Hint>}</li>)}</ul>
        : <Hint>No files are written.</Hint>}
      <Hint>Checked again when you launch.</Hint>
      <details className="disclosure">
        <summary>Launch details</summary>
        <DisclosureBody>
          <DetailList>
            <dt>Backend</dt><dd>{backendName}</dd>
            <dt>Program</dt><dd><code>{execution.program}</code></dd>
            <dt>Directory</dt><dd><code>{execution.workingDirectory ?? "—"}</code></dd>
            <dt>Arguments</dt><dd>{execution.arguments.length ? execution.arguments.map((argument, index) => <code key={`${index}-${argument}`}>{argument}</code>) : "—"}</dd>
            <dt>Environment</dt><dd>{Object.entries(execution.environment).length ? Object.entries(execution.environment).map(([key, value]) => <code key={key}>{key}={value}</code>) : "—"}</dd>
            {execution.fileCopies.length > 0 && <><dt>Copies</dt><dd>{execution.fileCopies.map((file) => <code key={file.destination}>{file.source} → {file.destination}</code>)}</dd></>}
          </DetailList>
          {execution.generatedFiles.map((file) => (
            <div className="grid gap-8 min-w-0" key={file.path}>
              <span className="font-mono text-12 text-ash wrap-anywhere">{file.path}</span>
              <Notice>{file.contents}</Notice>
            </div>
          ))}
          {compatibility.renderingEvidence.length > 0 && <div className="grid gap-8 min-w-0">
            <Label>Reference runs</Label>
            <Hint>Recorded on a reference setup, not necessarily yours or with your parameter values.</Hint>
            {compatibility.renderingEvidence.map((effect) => <div key={effect.shaderId}>
              <code>{effect.shaderId}</code>
              {effect.references.length === 0
                ? <Hint>Untested: no controlled rendering record for this source and backend.</Hint>
                : effect.references.map((reference) => <Hint key={reference.evidence}>{reference.backendRevision}: {reference.environment}. {reference.coverage} Record: {reference.evidence}</Hint>)}
            </div>)}
          </div>}
          {compatibility.issues.length > 0 && <IssueList issues={compatibility.issues} showCodes />}
        </DisclosureBody>
      </details>
    </Card>
  );
}
