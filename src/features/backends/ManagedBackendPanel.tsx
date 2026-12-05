import { useEffect, useState } from "react";
import { btn, Card, DetailList, DisclosureBody, Hint, Message, Notice, SplitRow, StatusTag } from "../../components/ui";
import { basalto } from "../../services/basalto";
import { messageOf } from "../../services/errors";
import type { ManagedBackendIntegrity, ManagedBackendStatus } from "../../types/domain";
import { useWorkspaceSafety } from "../../app/WorkspaceSafety";

export function ManagedBackendPanel({ onChanged, onOpenAbout }: { onChanged: () => void; onOpenAbout?: () => void }) {
  const safety = useWorkspaceSafety();
  const desktop = basalto.isDesktop();
  const [status, setStatus] = useState<ManagedBackendStatus | null>(null);
  const [busy, setBusy] = useState(desktop);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (!desktop) return;
    let active = true;
    void basalto.getManagedBackend().then(next => { if (active) setStatus(next); })
      .catch(cause => { if (active) setError(messageOf(cause)); })
      .finally(() => { if (active) setBusy(false); });
    return () => { active = false; };
  }, [desktop]);

  async function action(kind: "refresh" | "enable" | "disable") {
    if (busy || !desktop) return;
    setBusy(true); setError(null);
    try {
      if (kind === "enable" && !status?.canEnable) return;
      const next = await safety.run(() => kind === "enable" ? basalto.enableManagedBackend(status!.revision)
        : kind === "disable" ? basalto.disableManagedBackend() : basalto.getManagedBackend());
      setStatus(next);
      if (kind !== "refresh") onChanged();
    } catch (cause) {
      setError(messageOf(cause));
      // A failed operation is never presented as enabled. Refresh is explicit.
    } finally { setBusy(false); }
  }
  return <ManagedBackendCard status={status} busy={busy} error={error} desktop={desktop}
    onAction={kind => void action(kind)} onOpenAbout={onOpenAbout} />;
}

const INTEGRITY: Partial<Record<ManagedBackendIntegrity, string>> = { verified: "Files verified", bundled: "Included offline" };

export function ManagedBackendCard({ status, busy, error, desktop, onAction, onOpenAbout }: {
  status: ManagedBackendStatus | null; busy: boolean; error: string | null; desktop: boolean;
  onAction: (kind: "refresh" | "enable" | "disable") => void;
  onOpenAbout?: () => void;
}) {
  const needsInspection = Boolean(error || (status && !status.enabled && !status.canEnable));
  return <Card as="section" surface="raised" aria-label="Included vkBasalt build">
    <SplitRow>
      <span className="text-15 leading-[1.3] font-bold">Included build</span>
      {status && <StatusTag tone={status.enabled ? "ok" : needsInspection ? "warn" : "off"}>{status.enabled ? "Enabled" : "Not enabled"}</StatusTag>}
    </SplitRow>
    {!desktop ? <Message>Open the desktop app to enable it. Browser mode cannot install or test native graphics.</Message> : <>
      {status && <>
        <Hint>Build {status.revision} · {status.platform} · {INTEGRITY[status.integrity] ?? "Inspection needed"}</Hint>
        <Hint>
          For native 64-bit games launched by Basalto. No download, admin access or system-wide activation.
          {" "}Checks verify files and host libraries, not rendering.
          {status.enabled ? " Disabling keeps the retained files; running apps are unchanged." : " A system vkBasalt install is used while this is off."}
        </Hint>
        {(needsInspection || status.integrity === "needsAttention") && <Message tone="warn">{status.message}</Message>}
        {status.updateAvailable && <Message>{status.message}</Message>}
      </>}
      {error && <Message tone="error" alert>{error}</Message>}
      <div className="flex flex-wrap items-center gap-2">
        {status?.canEnable && <button type="button" className={btn("primary")} disabled={busy} onClick={() => onAction("enable")}>{status.updateAvailable ? "Enable updated build" : "Enable native effects"}</button>}
        {status?.enabled && <button type="button" className={btn()} disabled={busy} onClick={() => onAction("disable")}>Disable native effects</button>}
        {(needsInspection || !status) && <button type="button" className={btn("ghost")} disabled={busy} onClick={() => onAction("refresh")}>{busy ? "Checking…" : "Recheck readiness"}</button>}
        {status && onOpenAbout && <button type="button" className={btn("link")} onClick={onOpenAbout}>Build details and licences</button>}
      </div>
    </>}
  </Card>;
}

/** Pinned identity, destination and offline notices for the included build; shown on About. */
export function ManagedBuildDetails({ status }: { status: ManagedBackendStatus }) {
  return <DisclosureBody>
    <Hint>{status.message}</Hint>
    <DetailList>
      <dt>Build</dt><dd>{status.version} · {status.revision}</dd>
      <dt>Target</dt><dd>{status.platform}</dd>
      <dt>Local copy</dt><dd>{(status.payloadBytes / 1024 / 1024).toFixed(1)} MiB · no network transfer</dd>
      <dt>Destination</dt><dd><code>{status.destination}</code></dd>
      <dt>SHA-256</dt><dd><code>{status.payloadSha256}</code></dd>
    </DetailList>
    <Notice>{status.notices}</Notice>
  </DisclosureBody>;
}
