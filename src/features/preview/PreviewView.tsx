import { useEffect, useRef, useState } from "react";
import { btn, Card, DetailList, DisclosureBody, Field, FieldGroup, Hint, Icon, Label, Message, Notice, Page, PageHeader, Segmented, SplitRow, StatusTag, Tag } from "../../components/ui";
import { basalto } from "../../services/basalto";
import { messageOf } from "../../services/errors";
import type { Catalog } from "../../types/domain";
import { parsePresetKey, presetKey, previewActive, type PreviewPresentation, type PreviewReadiness, type PreviewScene, type PreviewStatus } from "../../types/preview";
import { refreshPreviewFrames, type FrameReceipts } from "./previewFrames";
import { starterPack } from "../library/starterContent";
import { useWorkspaceSafety } from "../../app/WorkspaceSafety";

export function PreviewView({ catalog, initialPreset, onBackends }: {
  catalog: Catalog; initialPreset?: string; onBackends: () => void;
}) {
  const safety = useWorkspaceSafety();
  const desktop = basalto.isDesktop();
  // Status comes from WorkspaceSafety, the only status poller.
  const status = safety.preview;
  const [readiness, setReadiness] = useState<PreviewReadiness | null>(null);
  const [scene, setScene] = useState<PreviewScene>("texture");
  const [presentation, setPresentation] = useState<PreviewPresentation>("nativeWindow");
  const [preset, setPreset] = useState(initialPreset ?? presetKey({ kind: "starter", id: "monochrome" }));
  const [images, setImages] = useState<{ id: string; baseline?: string; applied?: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const mounted = useRef(false);
  const latest = useRef(status);
  const fetching = useRef(false);
  const loaded = useRef<FrameReceipts>({});
  const active = previewActive(status);

  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  useEffect(() => {
    if (!desktop) return;
    let current = true;
    basalto.previewReadiness().then((next) => {
      if (!current) return;
      setReadiness(next);
      setScene(next.scenes.find(s => s.program && s.id !== "cube")?.id ?? "texture");
    }, (cause: unknown) => { if (current) setError(messageOf(cause)); });
    return () => { current = false; };
  }, [desktop]);

  // One frame-fetch chain at a time, always for the newest polled status: slow
  // captures can't queue an unbounded set of IPC reads, and frames are never
  // published for a session that has since been replaced.
  useEffect(() => {
    latest.current = status;
    if (fetching.current || status?.presentation !== "captured") return;
    fetching.current = true;
    void (async () => {
      try {
        let session: PreviewStatus | null;
        do {
          session = latest.current;
          if (session?.presentation !== "captured") break;
          const id = session.id;
          await refreshPreviewFrames(session, loaded.current, (run, kind) => basalto.previewImage(run, kind),
            () => mounted.current && latest.current?.id === id,
            (run, kind, url) => setImages(old => ({ ...(old?.id === run ? old : { id: run }), [kind]: url })));
        } while (mounted.current && latest.current !== session);
      } catch (cause) { if (mounted.current) setError(messageOf(cause)); }
      finally { fetching.current = false; }
    })();
  }, [status]);

  async function start() {
    if (busy || active) return;
    setBusy(true); setError(null); setImages(null);
    try {
      // setPreview also discards any status poll that began before Start.
      await safety.run(async () => safety.setPreview(await basalto.startPreview(scene, parsePresetKey(preset), presentation)));
    } catch (cause) { setError(messageOf(cause)); }
    finally { setBusy(false); }
  }
  async function stop() {
    if (!status || busy) return;
    setBusy(true); setError(null);
    try { await safety.stopPreview(); }
    catch (cause) { setError(messageOf(cause)); }
    finally { setBusy(false); }
  }
  async function refresh() {
    setBusy(true); setError(null);
    try { setReadiness(await basalto.previewReadiness()); }
    catch (cause) { setError(messageOf(cause)); }
    finally { setBusy(false); }
  }
  const selected = readiness?.scenes.find(s => s.id === scene);
  const missing = presentation === "nativeWindow" ? readiness?.windowMissing : readiness?.missing;
  const unsupportedScene = presentation === "nativeWindow" && scene === "cube";
  const blocked = Boolean(missing?.length);
  const locked = active || busy || !desktop;
  return <Page header={<PageHeader title="Preview" />}>
    {!desktop && <Message>Open the desktop app to run a real preview. Browser mode doesn’t simulate shader output.</Message>}
    <div className="grid grid-cols-[minmax(0,1.2fr)_minmax(0,1fr)] gap-20 narrow:grid-cols-1">
      <Field label="Preset"><select value={preset} disabled={locked} onChange={e => setPreset(e.target.value)}>
        <optgroup label="Included · no library changes">
          {starterPack.presets.map(item => <option key={item.id} value={presetKey({ kind: "starter", id: item.id })}>{item.name}</option>)}
        </optgroup>
        {catalog.presets.length > 0 && <optgroup label="Yours">{catalog.presets.map(p => <option key={p.id} value={presetKey({ kind: "saved", id: p.id })}>{p.name}</option>)}</optgroup>}
      </select></Field>
      <Field label="Scene"><select value={scene} disabled={locked} onChange={e => setScene(e.target.value as PreviewScene)}>
        {readiness?.scenes.filter(s => presentation === "captured" || s.id !== "cube").map(s => <option key={s.id} value={s.id} disabled={!s.program}>{s.name}{!s.program ? " — not installed" : ""}</option>)}
        {!readiness && <option value="texture">{desktop ? "Checking scenes…" : "Desktop required"}</option>}
      </select></Field>
    </div>
    <FieldGroup label="Mode" hint={presentation === "nativeWindow" ? "Split window for up to 60 s. Close it or press Esc to stop." : "Renders on a private display for 20 s and keeps the final frames."}>
      <SplitRow>
        <Segmented value={presentation} disabled={locked} options={[{ value: "nativeWindow", label: "Live window" }, { value: "captured", label: "Captured frames" }]}
          onChange={next => { setPresentation(next); if (next === "nativeWindow" && scene === "cube") setScene("texture"); }} />
        <div className="flex flex-wrap gap-2"><Tag variant="quiet">Native Vulkan only</Tag><Tag variant="quiet">Not a game test</Tag></div>
      </SplitRow>
    </FieldGroup>
    {blocked && <Message tone="warn">
      <strong>Preview needs setup</strong>
      <ul>{missing?.map(m => <li key={m}>{m}</li>)}</ul>
      {!active && <div className="flex flex-wrap items-center gap-2"><button className={btn("default", "sm")} disabled={busy} onClick={onBackends}>Backend setup</button><button className={btn("ghost", "sm")} disabled={busy} onClick={() => void refresh()}>Recheck</button></div>}
    </Message>}
    {error && <Message tone="error" alert>{error}{!active && <div><button className={btn("default", "sm")} disabled={!desktop || busy} onClick={() => void refresh()}>Recheck</button></div>}</Message>}
    <div>
      {active ? <button className={btn("primary", "lg")} disabled={busy} onClick={() => void stop()}>Stop preview</button>
        : <button className={btn("primary", "lg")} disabled={!desktop || busy || !readiness || blocked || !selected?.program || unsupportedScene} onClick={() => void start()}><Icon name="play" size={16} />Start preview</button>}
    </div>
    <PreviewComparison status={status} baseline={images?.id === status?.id ? images?.baseline : undefined} applied={images?.id === status?.id ? images?.applied : undefined} />
    <details className="disclosure"><summary>Requirements</summary>
      <DisclosureBody>
        {selected && <Hint>{selected.description}</Hint>}
        {readiness && <Hint>{readiness.backendDescription}</Hint>}
        <Hint>The live window needs X11/XWayland and a Vulkan driver; captured frames also need Xvfb and ImageMagick. Only Basalto’s own test displays are captured, never your desktop.</Hint>
        <div><button className={btn("default", "sm")} disabled={!desktop || busy || active} onClick={() => void refresh()}>Recheck readiness</button></div>
      </DisclosureBody>
    </details>
  </Page>;
}

export function PreviewComparison({ status, baseline, applied }: { status: PreviewStatus | null; baseline?: string; applied?: string }) {
  if (!status) return null;
  const nativeWindow = status.presentation === "nativeWindow";
  const running = previewActive(status);
  const phaseLabel = { preparing: "Preparing", baseline: "Preparing original", applied: "Applying preset", live: "Live", complete: "Finished", cancelled: "Stopped", failed: "Failed" }[status.phase];
  const tone = running ? "busy" : status.phase === "failed" ? "bad" : status.phase === "complete" ? "ok" : "off";
  return <section className="flex flex-col gap-12 min-w-0" aria-label="Preview comparison">
    <Card role="status">
      <SplitRow><span className="text-15 leading-[1.3] font-bold">{status.presetName}</span><StatusTag tone={tone}>{phaseLabel}</StatusTag></SplitRow>
      <Hint>{status.message}</Hint>
      {nativeWindow && <Hint>{running ? "Comparison in a separate window" : "Comparison window closed"} · original left, preset right · no screenshots saved.</Hint>}
    </Card>
    {!nativeWindow && <>
      <div className="grid grid-cols-2 gap-2 narrow:grid-cols-1 [&_figure]:m-0 [&_figure]:min-w-0 [&_figure]:grid [&_figure]:gap-8 [&_figure]:bg-surface [&_figure]:p-12 [&_img]:block [&_img]:w-full [&_img]:aspect-[4/3] [&_img]:object-contain [&_img]:bg-black">{([["Original", baseline], ["Preset applied", applied]] as const).map(([label, source]) =>
        <figure key={label}><Label as="figcaption">{label}</Label>{source ? <img src={source} alt={`${label}: actual native test capture`} /> : <div className="grid place-items-center w-full aspect-[4/3] bg-black p-16 text-ash text-13 text-center">{running ? "Waiting for this capture…" : "No capture available"}</div>}</figure>)}</div>
      <Hint>{status.phase === "live" ? "Live · sampled motion for 20 s" : !running ? "Stopped · final frames kept" : "Preparing"}. Actual captures, not synchronized; refresh is capped at 6/s and is not game FPS.</Hint>
    </>}
    <details className="disclosure"><summary>Run details and logs</summary>
      <DisclosureBody>
        {nativeWindow && <Hint>Both scenes render directly through Vulkan, without a capture-refresh cap. Independent animation, not synchronized frames.</Hint>}
        <DetailList>
          <dt>Backend</dt><dd>{status.backendId}</dd>
          <dt>Scene</dt><dd>{status.scene}</dd>
          <dt>Run</dt><dd><code>{status.id}</code></dd>
          <dt>Evidence</dt><dd><code>{status.evidenceDirectory}</code></dd>
          {!nativeWindow && <><dt>Frames</dt><dd>baseline {status.baselineFrame}, applied {status.appliedFrame}</dd></>}
        </DetailList>
        <Hint>Leaving this page doesn’t stop a run. Results are not benchmark scores. Files survive restart.</Hint>
        <Notice>{status.diagnostics || "Logs are collected when the run stops."}</Notice>
      </DisclosureBody>
    </details>
  </section>;
}
