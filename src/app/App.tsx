import { useCallback, useEffect, useRef, useState } from "react";

import { btn, dotClass, Hint, Icon, type IconName, Label, statusClass, Tag } from "../components/ui";
import { AboutView } from "../features/about/AboutView";
import { BackendsView } from "../features/backends/BackendsView";
import { GamesView } from "../features/games/GamesView";
import { PresetsView } from "../features/presets/PresetsView";
import { PreviewView } from "../features/preview/PreviewView";
import { ShadersView } from "../features/shaders/ShadersView";
import { basalto } from "../services/basalto";
import { messageOf } from "../services/errors";
import { EMPTY_CATALOG, type BackendDescriptor, type Catalog } from "../types/domain";
import { previewActive } from "../types/preview";
import type { CatalogMutation, View } from "../types/ui";
import { WorkspaceSafety, useWorkspaceSafety } from "./WorkspaceSafety";

const NAVIGATION: Array<{ id: View; label: string; icon: IconName }> = [
  { id: "games", label: "Games", icon: "games" },
  { id: "presets", label: "Presets", icon: "presets" },
  { id: "shaders", label: "Shaders", icon: "shaders" },
  { id: "preview", label: "Preview", icon: "preview" },
  { id: "backends", label: "Backends", icon: "backends" },
];

const NAV_BUTTON = "flex items-center gap-12 px-12 border-0 bg-transparent text-fg-2 font-medium text-left enabled:hover:bg-raised enabled:hover:text-fg [&[aria-current]]:bg-ember [&[aria-current]]:text-ember-ink [&[aria-current]]:font-bold [&[aria-current]:hover:not(:disabled)]:bg-ember-hover [&[aria-current]:hover:not(:disabled)]:text-ember-ink";
/** Where a navigation button sits: in the main list, or alone at the foot of the sidebar. */
const NAV_PLACE = {
  list: "w-full min-h-44 phone:w-auto",
  foot: "mt-4 -mx-12 w-[calc(100%+24px)] min-h-38 text-13",
} as const;

/** A sidebar navigation button; the current page's is filled in ember. */
function NavButton({ place, current, disabled, onClick, children }: {
  place: keyof typeof NAV_PLACE;
  current: boolean;
  disabled: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button className={`${NAV_BUTTON} ${NAV_PLACE[place]}`} disabled={disabled} aria-current={current ? "page" : undefined} onClick={onClick}>
      {children}
    </button>
  );
}

type Toast = { id: number; message: string; kind: "status" | "alert" };

export default function App() {
  const [view, setView] = useState<View>("games");
  // Preview has its own Stop control; every other view shows the global running-preview banner.
  return <WorkspaceSafety showPreviewBanner={view !== "preview"}><Workspace view={view} setView={setView} /></WorkspaceSafety>;
}

function Workspace({ view, setView }: { view: View; setView: (view: View) => void }) {
  const safety = useWorkspaceSafety();
  const [previewPreset, setPreviewPreset] = useState<string | undefined>();
  const [catalog, setCatalog] = useState<Catalog>(EMPTY_CATALOG);
  const [backends, setBackends] = useState<BackendDescriptor[]>([]);
  const [busy, setBusy] = useState(true);
  const [toast, setToast] = useState<Toast | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const loading = useRef(false);
  const toastId = useRef(0);
  const desktop = basalto.isDesktop();

  const notify = useCallback((message: string, kind: Toast["kind"] = "status") => {
    toastId.current += 1;
    setToast({ id: toastId.current, message, kind });
  }, []);

  useEffect(() => {
    if (toast?.kind !== "status") return;
    const timer = setTimeout(() => setToast((current) => current?.id === toast.id ? null : current), 4000);
    return () => clearTimeout(timer);
  }, [toast]);

  const load = useCallback(async () => {
    if (loading.current) return;
    loading.current = true;
    try {
      // Native reads are requested one at a time, never in parallel.
      const [nextCatalog, nextBackends] = await safety.run(async () => [await basalto.getCatalog(), await basalto.listBackends()] as const);
      setCatalog(nextCatalog);
      setBackends(nextBackends);
      setLoadError(null);
    } catch (error) {
      setLoadError(messageOf(error));
    } finally {
      loading.current = false;
      setBusy(false);
    }
  }, [safety.run]);

  useEffect(() => {
    void load();
  }, [load]);

  // Re-detection after enabling a backend: a failure is a message, not a failed library load.
  async function refreshBackends() {
    try {
      setBackends(await safety.run(() => basalto.listBackends()));
    } catch (error) {
      notify(messageOf(error), "alert");
    }
  }

  const mutate: CatalogMutation = async (operation, successMessage) => {
    setToast(null);
    try {
      setCatalog(await safety.run(operation));
      notify(typeof successMessage === "function" ? successMessage() : successMessage);
      return true;
    } catch (error) {
      notify(messageOf(error), "alert");
      return false;
    }
  };

  async function navigate(next: View, select?: () => void) {
    if (next === view && !select) return;
    if (!(await safety.confirmDiscard())) return;
    select?.();
    setView(next);
  }

  function content() {
    if (busy) {
      return (
        <div className="flex-1 grid place-content-center justify-items-start gap-12 p-40 max-w-560 mx-auto" role="status">
          <span className={statusClass("busy")}>Loading Basalto…</span>
        </div>
      );
    }
    if (loadError) {
      return (
        <div className="flex-1 grid place-content-center justify-items-start gap-12 p-40 max-w-560 mx-auto" role="alert">
          <h1 className="text-30 leading-[1.02] font-extrabold font-stretch-125% tracking-[-0.005em]">Unable to load your library</h1>
          <Hint>{loadError}</Hint>
          <Hint>Your files were not replaced.</Hint>
          <button className={btn("primary")} disabled={safety.pending} onClick={() => void load()}>Retry loading</button>
        </div>
      );
    }
    switch (view) {
      case "games":
        return <GamesView catalog={catalog} backends={backends} mutate={mutate} onNavigate={(next) => void navigate(next)} />;
      case "presets":
        return <PresetsView catalog={catalog} mutate={mutate} onPreview={(key) => void navigate("preview", () => setPreviewPreset(key))} />;
      case "shaders":
        return <ShadersView catalog={catalog} mutate={mutate} />;
      case "preview":
        return <PreviewView catalog={catalog} initialPreset={previewPreset} onBackends={() => void navigate("backends")} />;
      case "backends":
        return <BackendsView backends={backends} onRefresh={() => void refreshBackends()} onOpenAbout={() => void navigate("about")} />;
      case "about":
        return <AboutView catalog={catalog} mutate={mutate} />;
    }
  }

  return (
    <div className="grid grid-cols-[216px_minmax(0,1fr)] flex-1 min-h-0 narrow:grid-cols-[188px_minmax(0,1fr)] phone:block">
      <aside className="bg-surface pt-22 px-12 pb-16 flex flex-col gap-4 min-h-0 overflow-y-auto phone:py-14 [&_nav]:grid [&_nav]:gap-4 phone:[&_nav]:flex phone:[&_nav]:flex-wrap">
        <div className="flex items-center gap-10 pt-4 px-12 pb-26 text-17 font-extrabold font-stretch-125% tracking-wordmark uppercase before:content-[''] before:size-14 before:bg-ember before:flex-none phone:pb-12">Basalto</div>
        <nav aria-label="Main navigation">
          {NAVIGATION.map((item) => (
            <NavButton key={item.id} place="list" current={view === item.id} disabled={safety.pending}
              onClick={() => void navigate(item.id, item.id === "preview" && view !== "preview" ? () => setPreviewPreset(undefined) : undefined)}>
              <Icon name={item.icon} />{item.label}
            </NavButton>
          ))}
        </nav>
        <div className="mt-auto pt-18 px-12 border-t border-line grid gap-10 phone:hidden">
          {desktop ? <>
            <Label>Backends</Label>
            {backends.map((backend) => (
              <span className="flex items-center gap-10 text-13 text-fg-2 min-w-0 [&_span:last-child]:truncate" key={backend.id} title={backend.availability.status === "unavailable" ? backend.availability.reason : undefined}>
                <span className={dotClass(backend.availability.status === "available" ? "ok" : "off")} aria-hidden="true" />
                <span>{backend.name}<span className="sr-only"> · {backend.availability.status}</span></span>
              </span>
            ))}
          </> : <Tag variant="quiet" title="Native operations need the desktop app">Browser mode</Tag>}
          <NavButton place="foot" current={view === "about"} disabled={safety.pending} onClick={() => void navigate("about")}>
            <Icon name="about" size={16} />About
          </NavButton>
        </div>
      </aside>
      <main className="min-w-0 min-h-0 flex flex-col relative">
        <fieldset className="flex-1 min-h-0 min-w-0 flex flex-col border-0 m-0 p-0" disabled={safety.pending || (view !== "preview" && previewActive(safety.preview))}>
          {content()}
        </fieldset>
        {toast && (
          <div className="absolute left-24 bottom-20 z-40 grid gap-2 max-w-[min(440px,calc(100%-40px))]">
            <div className={`flex items-center gap-14 min-h-52 py-8 pr-6 pl-16 bg-fg text-ground text-14 shadow-pop before:content-[''] before:size-10 before:flex-none [&>span]:flex-1 [&>span]:wrap-anywhere ${toast.kind === "alert" ? "before:bg-bad" : "before:bg-ok"}`} role={toast.kind}>
              <span>{toast.message}</span>
              <button className="grid place-items-center p-0 border-0 flex-none size-40 bg-transparent text-ground hover:bg-black/8" aria-label="Dismiss message" onClick={() => setToast(null)}><Icon name="close" size={16} /></button>
            </div>
          </div>
        )}
      </main>
    </div>
  );
}
