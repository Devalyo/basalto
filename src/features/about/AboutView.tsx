import { useEffect, useState } from "react";

import { btn, Card, CardTitle, DetailList, Hint, Label, Message, Notice, Page, PageHeader, SplitRow } from "../../components/ui";
import { basalto } from "../../services/basalto";
import { messageOf } from "../../services/errors";
import type { Catalog, ManagedBackendStatus } from "../../types/domain";
import type { PreviewReadiness } from "../../types/preview";
import type { CatalogMutation } from "../../types/ui";
import { ManagedBuildDetails } from "../backends/ManagedBackendPanel";
import { starterPack } from "../library/starterContent";
import { useStarterContent } from "../library/useStarterContent";
import pkg from "../../../package.json";

const THIRD_PARTY_FILE = "/usr/share/doc/basalto/THIRD_PARTY_LICENSES.txt";

/** The generated licence notices (about 240 KB), loaded only when the reader opens them. */
function ThirdPartyLicences() {
  const [text, setText] = useState<string | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const load = (open: boolean) => {
    if (!open || text !== null) return;
    import("../../../THIRD_PARTY_LICENSES.txt?raw").then((module) => setText(module.default), (cause: unknown) => setFailure(messageOf(cause)));
  };
  return (
    <details className="disclosure" onToggle={(event) => load(event.currentTarget.open)}>
      <summary>Third-party licences</summary>
      {failure ? <Message tone="error">The licence texts could not be loaded: {failure}</Message>
        : <Notice>{text ?? "Loading…"}</Notice>}
    </details>
  );
}

/** Licences, provenance and pinned identities, kept out of everyday screens but always available offline. */
export function AboutView({ catalog, mutate }: { catalog: Catalog; mutate: CatalogMutation }) {
  const desktop = basalto.isDesktop();
  const starter = useStarterContent(catalog, mutate);
  const [managed, setManaged] = useState<ManagedBackendStatus | null>(null);
  const [preview, setPreview] = useState<PreviewReadiness | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!desktop) return;
    let active = true;
    void (async () => {
      // Sequential reads: native checks share one lifecycle.
      try { const next = await basalto.getManagedBackend(); if (active) setManaged(next); } catch (cause) { if (active) setError(messageOf(cause)); }
      try { const next = await basalto.previewReadiness(); if (active) setPreview(next); } catch (cause) { if (active) setError(messageOf(cause)); }
    })();
    return () => { active = false; };
  }, [desktop]);

  return (
    <Page header={<PageHeader title="About" />}>
      <Card as="section">
        <SplitRow><CardTitle>Basalto</CardTitle><Label>Version {pkg.version}</Label></SplitRow>
        <Hint>One place to manage games, shaders and presets across Linux post-processing backends.</Hint>
      </Card>
      {error && <Message tone="error" alert>{error}</Message>}

      <Card as="section" aria-labelledby="about-collection">
        <SplitRow>
          <CardTitle id="about-collection">Included collection</CardTitle>
          <Label>Revision {starterPack.revision}</Label>
        </SplitRow>
        <Hint>
          {starterPack.effects.length} original project effects and {starterPack.presets.length} presets, not copies of SweetFX; no third-party shader pack is included.
          {" "}Included effects have no depth, texture or live controls. Compatibility checks requirements, not rendering; Gamescope has been rendered only in a controlled test (one effect, nested session), not with games.
        </Hint>
        <Hint>{starterPack.licenseStatus}</Hint>
        <div className="flex flex-wrap items-center gap-2">
          <button type="button" className={btn()} disabled={!desktop || starter.pending !== null} onClick={() => void starter.add(null)}>
            {starter.pending ? "Working…" : "Verify included effects"}
          </button>
        </div>
        <details className="disclosure">
          <summary>SHA-256 identities</summary>
          <DetailList disclosureBody>
            {starterPack.effects.map((effect) => <div key={effect.id} className="contents"><dt>{effect.name}</dt><dd><code>{effect.sha256}</code></dd></div>)}
          </DetailList>
        </details>
      </Card>

      <Card as="section" aria-labelledby="about-vkbasalt">
        <CardTitle id="about-vkbasalt">Included vkBasalt build</CardTitle>
        {managed ? <details className="disclosure"><summary>Build, destination and licences</summary><ManagedBuildDetails status={managed} /></details>
          : <Hint>{desktop ? "Reading build details…" : "Available in the desktop app."}</Hint>}
      </Card>

      <Card as="section" aria-labelledby="about-vkmark">
        <CardTitle id="about-vkmark">Preview scenes</CardTitle>
        {preview?.includedTool ? <>
          <Hint>{preview.includedTool.revision}. Extracted on first preview into <code>{preview.includedTool.directory}</code>, with source, build instructions and licence texts. Changed files are preserved and block use.</Hint>
          <details className="disclosure"><summary>vkmark licences</summary><Notice>{preview.includedTool.notices}</Notice></details>
        </> : <Hint>{desktop ? "No bundled scene tool detected." : "Available in the desktop app."}</Hint>}
      </Card>

      <Card as="section" aria-labelledby="about-third-party">
        <CardTitle id="about-third-party">Third-party software</CardTitle>
        <Hint>Basalto is built on open-source Rust crates and npm packages, among them Tauri, React and Tailwind CSS. The interface fonts, Archivo (Omnibus-Type) and JetBrains Mono (JetBrains), are under the SIL Open Font License 1.1 and bundled for offline use.</Hint>
        <Hint>Their licence texts are below. Installed packages also place them in <code>{THIRD_PARTY_FILE}</code>.</Hint>
        <ThirdPartyLicences />
      </Card>
    </Page>
  );
}
