import { createContext, useCallback, useContext, useEffect, useRef, useState } from "react";
import { btn } from "../components/ui";
import { basalto } from "../services/basalto";
import { messageOf } from "../services/errors";
import { previewActive, type PreviewStatus } from "../types/preview";

/** Captured previews refresh frames up to ~6/s; otherwise status is checked once a second. */
export function previewPollDelay(status: PreviewStatus | null): number {
  return status?.presentation === "captured" && previewActive(status) ? 167 : 1000;
}

const defaults = {
  pending: false, dirty: false, preview: null as PreviewStatus | null,
  markDirty: () => {}, clearDirty: () => {}, confirmDiscard: async (_clear = true) => true,
  confirmAction: async (_message: string) => false,
  run: async <T,>(operation: () => Promise<T>): Promise<T> => operation(),
  setPreview: (_status: PreviewStatus | null) => {},
  stopPreview: async () => {},
};
const Safety = createContext(defaults);
export const useWorkspaceSafety = () => useContext(Safety);

/**
 * UI coordination only. The Rust lifecycle remains the authoritative write guard.
 * `showPreviewBanner` is off on the Preview page, which has its own Stop control.
 */
export function WorkspaceSafety({ showPreviewBanner = true, children }: { showPreviewBanner?: boolean; children: React.ReactNode }) {
  const [pending, setPending] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [preview, updatePreview] = useState<PreviewStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [stopping, setStopping] = useState(false);
  const pendingRef = useRef(false);
  const dirtyRef = useRef(false);
  const previewRef = useRef<PreviewStatus | null>(null);
  const previewRevision = useRef(0);
  const markDirty = useCallback(() => { dirtyRef.current = true; setDirty(true); }, []);
  const clearDirty = useCallback(() => { dirtyRef.current = false; setDirty(false); }, []);
  const confirmAction = useCallback(async (message: string) => {
    if (pendingRef.current) return false;
    pendingRef.current = true;
    setPending(true);
    try {
      // The desktop app asks through the typed dialog API, not its legacy
      // window.confirm shim. Native dialogs are asynchronous; only a resolved
      // true authorizes the action.
      return (await (basalto.isDesktop() ? basalto.confirm(message) : window.confirm(message))) === true;
    } catch (cause) {
      setError(`Could not confirm the action. Nothing was changed. ${messageOf(cause)}`);
      return false;
    } finally { pendingRef.current = false; setPending(false); }
  }, []);
  const confirmDiscard = useCallback(async (clear = true) => {
    if (pendingRef.current) return false;
    if (dirtyRef.current && !(await confirmAction("Discard unsaved changes?"))) return false;
    // An operation that replaces the open draft only if it succeeds (copying an
    // included preset, deleting the item being edited) passes clear = false, so
    // the draft stays protected until then.
    if (clear) clearDirty();
    return true;
  }, [clearDirty, confirmAction]);
  const setPreview = useCallback((status: PreviewStatus | null) => {
    previewRevision.current += 1;
    previewRef.current = status;
    updatePreview(status);
  }, []);
  const run = useCallback(async <T,>(operation: () => Promise<T>): Promise<T> => {
    if (pendingRef.current) throw new Error("An operation is already in progress. Wait for it to finish.");
    if (previewActive(previewRef.current)) throw new Error("Stop the running preview before changing the library or setup.");
    pendingRef.current = true;
    setPending(true);
    try { return await operation(); }
    finally { pendingRef.current = false; setPending(false); }
  }, []);

  useEffect(() => {
    const unload = (event: BeforeUnloadEvent) => {
      if (dirtyRef.current || pendingRef.current) { event.preventDefault(); event.returnValue = ""; }
    };
    window.addEventListener("beforeunload", unload);
    let disposed = false;
    let unlisten: (() => void) | undefined;
    if (basalto.isDesktop()) {
      void basalto.onCloseRequested(async event => {
        if (!(await confirmDiscard())) event.preventDefault();
      }).then(off => {
        if (disposed) off(); else unlisten = off;
      }).catch(cause => { if (!disposed) setError(messageOf(cause)); });
    }
    return () => { disposed = true; unlisten?.(); window.removeEventListener("beforeunload", unload); };
  }, [confirmDiscard]);

  // The only preview status poller. A result requested before setPreview (for
  // example a poll begun before Start) is discarded so it can't replace the new session.
  useEffect(() => {
    if (!basalto.isDesktop()) return;
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    async function poll() {
      const revision = previewRevision.current;
      try {
        const status = await basalto.previewStatus();
        if (active && revision === previewRevision.current) {
          previewRef.current = status; updatePreview(status);
        }
      } catch (cause) { if (active) setError(messageOf(cause)); }
      if (active) timer = setTimeout(() => void poll(), previewPollDelay(previewRef.current));
    }
    void poll();
    return () => { active = false; clearTimeout(timer); };
  }, []);

  // Asks the core to stop the preview shown here. Each Stop control keeps its
  // own progress and failure next to it: the banner below, or the Preview page.
  async function stopPreview() {
    if (preview) await basalto.stopPreview(preview.id);
  }
  async function stop() {
    if (!preview || stopping) return;
    setStopping(true); setError(null);
    try { await stopPreview(); }
    catch (cause) { setError(messageOf(cause)); }
    finally { setStopping(false); }
  }
  return <Safety.Provider value={{ pending, dirty, preview, markDirty, clearDirty, confirmDiscard, confirmAction, run, setPreview, stopPreview }}>
    <div className="flex flex-col h-dvh phone:h-auto phone:min-h-dvh">
    {showPreviewBanner && previewActive(preview) && <div className="flex flex-wrap items-center justify-between gap-y-10 gap-x-16 py-10 pr-20 pl-24 font-semibold bg-ember text-ember-ink" role="status">
      <span>Preview running · library and setup changes are paused</span>
      <button className={btn("ink", "sm")} disabled={stopping} onClick={() => void stop()}>{stopping ? "Stopping…" : "Stop preview"}</button>
    </div>}
    {pending && <div className="relative h-3 overflow-hidden bg-surface flex-none after:content-[''] after:absolute after:top-0 after:bottom-0 after:w-[30%] after:bg-ember after:animate-progress" role="status"><span className="sr-only">Working…</span></div>}
    {error && <div className="flex flex-wrap items-center justify-between gap-y-10 gap-x-16 py-10 pr-20 pl-24 font-semibold bg-error-bg text-error-fg" role="alert"><span>{error}</span><button className={btn("ghost", "sm")} onClick={() => setError(null)}>Dismiss</button></div>}
    {children}
    </div>
  </Safety.Provider>;
}
