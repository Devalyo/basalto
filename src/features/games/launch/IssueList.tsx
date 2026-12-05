import type { CompatibilityResult } from "../../../types/domain";

/** Compatibility issues as sentences; `showCodes` puts the core's issue code before each, for the technical details. */
export function IssueList({ issues, showCodes = false }: { issues: CompatibilityResult["issues"]; showCodes?: boolean }) {
  return (
    <ul className="grid gap-6 m-0 p-0 list-none text-13 leading-[1.45] text-fg-2 [&_code]:text-ash [&_code]:mr-8">
      {issues.map((issue) => <li key={`${issue.code}-${issue.message}`}>{showCodes && <code>{issue.code}</code>}{issue.message}</li>)}
    </ul>
  );
}
