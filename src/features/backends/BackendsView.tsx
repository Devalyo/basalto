import { btn, Card, CardTitle, Hint, Icon, Label, Message, Page, PageHeader, SplitRow, StatusTag, Tag } from "../../components/ui";
import { basalto } from "../../services/basalto";
import type { BackendDescriptor } from "../../types/domain";
import { FORMAT_LABEL } from "../shaders/formats";
import { ManagedBackendPanel } from "./ManagedBackendPanel";

/** Every backend is shown as a peer: availability, detected location and declared capabilities. */
export function BackendsView({ backends, onRefresh, onOpenAbout }: {
  backends: BackendDescriptor[];
  onRefresh: () => void;
  onOpenAbout?: () => void;
}) {
  const desktop = basalto.isDesktop();
  // The included build is shown in the card of the backend that reports one.
  const managedHost = backends.some((backend) => backend.managedBuild);
  return (
    <Page header={
      <PageHeader title="Backends" count={backends.length}>
        <button type="button" className={btn()} onClick={onRefresh}><Icon name="refresh" size={16} />Refresh detection</button>
      </PageHeader>
    }>
      {!desktop && <Message>Detection runs in the desktop app. Browser mode lists no backends.</Message>}
      {!managedHost && <ManagedBackendPanel onChanged={onRefresh} onOpenAbout={onOpenAbout} />}
      <div className="grid grid-cols-2 gap-2 items-start narrow:grid-cols-1">
        {backends.map((backend) => (
          <BackendCard key={backend.id} backend={backend}>
            {backend.managedBuild && <ManagedBackendPanel onChanged={onRefresh} onOpenAbout={onOpenAbout} />}
          </BackendCard>
        ))}
      </div>
    </Page>
  );
}

export function BackendCard({ backend, children }: { backend: BackendDescriptor; children?: React.ReactNode }) {
  const { capabilities, availability } = backend;
  const flags: Array<[string, boolean]> = [
    ["Effect ordering", capabilities.effectOrdering],
    ["External textures", capabilities.externalTextures],
    ["Depth buffer", capabilities.depthBuffer],
    ["Included effect controls", capabilities.curatedParameters],
    ["Updates a running game", backend.liveUpdates],
    ["Runtime shader controls", capabilities.runtimeParameters],
  ];
  return (
    <Card as="section" aria-labelledby={`backend-${backend.id}`}>
      <SplitRow>
        <CardTitle id={`backend-${backend.id}`}>{backend.name}</CardTitle>
        <Tag variant={backend.role === "primary" ? undefined : "quiet"}>{backend.role === "primary" ? "Primary" : "Experimental"}</Tag>
      </SplitRow>
      <StatusTag tone={availability.status === "available" ? "ok" : "off"}>{availability.status === "available" ? "Available" : "Unavailable"}</StatusTag>
      {availability.status === "unavailable" && <Hint>{availability.reason}</Hint>}
      {backend.detectedPath && <span className="font-mono text-12 text-ash wrap-anywhere">{backend.detectedPath}</span>}
      {children}
      <dl className="grid gap-2 m-0 [&>div]:flex [&>div]:justify-between [&>div]:items-center [&>div]:gap-12 [&>div]:min-h-34 [&>div]:px-12 [&>div]:bg-raised [&>div]:text-13 [&_dt]:text-fg-2 [&_dd]:m-0" aria-label={`${backend.name} capabilities`}>
        <div><dt>Effects</dt><Label as="dd">{capabilities.maxEffects === null ? "No limit" : `Up to ${capabilities.maxEffects}`}</Label></div>
        {flags.map(([label, enabled]) => <div key={label}><dt>{label}</dt><dd><StatusTag tone={enabled ? "ok" : "off"}>{enabled ? "Yes" : "No"}</StatusTag></dd></div>)}
      </dl>
      <div className="flex flex-wrap gap-2">{capabilities.shaderFormats.map((format) => <Tag variant="quiet" key={format}>{FORMAT_LABEL[format]}</Tag>)}</div>
    </Card>
  );
}
