import { Fragment, useState } from "react";

import { btn, dotClass, Drawer, EmptyState, Icon, iconBtn, Label, Page, PageHeader, Tag } from "../../components/ui";
import { useWorkspaceSafety } from "../../app/WorkspaceSafety";
import type { BackendDescriptor, Catalog, Game } from "../../types/domain";
import type { CatalogMutation, View } from "../../types/ui";
import { useLibraryList } from "../library/useLibraryList";
import { SetupStrip, setupSteps, type SetupStepId } from "../setup/SetupStrip";
import { GameForm } from "./GameForm";
import { environmentLabel, graphicsLabel } from "./labels";
import { LaunchPanel } from "./LaunchPanel";

type GameTab = "launch" | "edit";
type Selection = { kind: "game"; id: string; tab: GameTab } | { kind: "new" } | null;

const GAME_TABS = [
  { id: "launch", label: "Launch" },
  { id: "edit", label: "Edit" },
] as const;

export function GamesView({ catalog, backends, mutate, onNavigate }: {
  catalog: Catalog;
  backends: BackendDescriptor[];
  mutate: CatalogMutation;
  onNavigate: (view: View) => void;
}) {
  const safety = useWorkspaceSafety();
  const library = useLibraryList(catalog.games, "games");
  const [selection, setSelection] = useState<Selection>(null);
  const steps = setupSteps(catalog, backends);
  const selectedGame = selection?.kind === "game" ? catalog.games.find((game) => game.id === selection.id) : undefined;

  async function select(next: Selection) {
    if (!(await safety.confirmDiscard())) return;
    setSelection(next);
  }

  function step(id: SetupStepId) {
    if (id === "backend") onNavigate("backends");
    else if (id === "preset") onNavigate("presets");
    else if (id === "game" || !catalog.games.length) void select({ kind: "new" });
    else {
      const target = catalog.games.find((game) => !game.assignedPresetId) ?? catalog.games[0]!;
      void select({ kind: "game", id: target.id, tab: "launch" });
    }
  }

  return (
    <div className="flex-1 min-h-0 flex narrow:relative">
      <Page header={
        <PageHeader title="Games" count={catalog.games.length}>
          {library.search}
          <button type="button" className={btn("primary")} onClick={() => void select({ kind: "new" })}><Icon name="plus" size={16} />Add game</button>
        </PageHeader>
      }>
        {!steps.every((item) => item.done) && <SetupStrip steps={steps} onStep={step} />}
        {catalog.games.length === 0
          ? <EmptyState title="No games yet" detail="Add one by its executable or command. Presets can be tried in Preview without a game." />
          : <div className="grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-2">
            {library.items.map((game) => (
              <GameTile key={game.id} game={game} catalog={catalog} selected={selectedGame?.id === game.id}
                onOpen={(tab) => void select({ kind: "game", id: game.id, tab })} />
            ))}
          </div>}
        {library.footer}
      </Page>
      {selection?.kind === "new" && (
        <AddGameDrawer mutate={mutate} onClose={() => void select(null)}
          onSaved={(id) => setSelection({ kind: "game", id, tab: "launch" })} />
      )}
      {selection?.kind === "game" && selectedGame && (
        <Drawer eyebrow={`${environmentLabel(selectedGame)} · ${graphicsLabel(selectedGame)}`} title={selectedGame.name}
          onClose={() => void select(null)}
          tabs={{ label: "Game sections", items: GAME_TABS, active: selection.tab,
            onChange: (tab) => void select({ kind: "game", id: selectedGame.id, tab }) }}>
          {/* Keyed so each game and tab starts from fresh state. */}
          <Fragment key={`${selectedGame.id}-${selection.tab}`}>
            {selection.tab === "launch" && <LaunchPanel game={selectedGame} catalog={catalog} backends={backends} mutate={mutate} />}
            {selection.tab === "edit" && <GameForm game={selectedGame} mutate={mutate}
              onSaved={(id) => setSelection({ kind: "game", id, tab: "edit" })} onDeleted={() => setSelection(null)} />}
          </Fragment>
        </Drawer>
      )}
    </div>
  );
}

function GameTile({ game, catalog, selected, onOpen }: {
  game: Game;
  catalog: Catalog;
  selected: boolean;
  onOpen: (tab: GameTab) => void;
}) {
  const preset = catalog.presets.find((item) => item.id === game.assignedPresetId);
  const missing = Boolean(game.assignedPresetId) && !preset;
  return (
    <article className={`relative flex flex-col gap-12 min-w-0 min-h-184 p-18 ${selected ? "bg-raised shadow-[inset_0_0_0_2px_var(--color-ember)]" : "bg-surface"}`}>
      <div className="flex justify-between items-start gap-8">
        <Tag>{environmentLabel(game)}</Tag>
        <Label>{graphicsLabel(game)}</Label>
      </div>
      <h2 className="text-19 leading-[1.15] font-extrabold font-stretch-112% wrap-anywhere"><button type="button" className="inline cursor-pointer focus-visible:outline-none after:content-[''] after:absolute after:inset-0 focus-visible:after:outline-2 focus-visible:after:outline-ember focus-visible:after:-outline-offset-2" onClick={() => onOpen("launch")}>{game.name}</button></h2>
      <div className="mt-auto flex justify-between items-center gap-8 relative z-1">
        <span className="text-13 text-ash flex items-center gap-8 min-w-0 [&_strong]:text-fg [&_strong]:font-semibold [&_strong]:truncate">
          <span className={dotClass(preset ? "ok" : missing ? "bad" : "off")} aria-hidden="true" />
          {preset ? <strong>{preset.name}</strong> : missing ? "Missing preset" : "No preset"}
        </span>
        <button type="button" className={iconBtn("accent")} aria-label={`Review launch for ${game.name}`} title="Review and launch"
          disabled={!preset} onClick={() => onOpen("launch")}>
          <Icon name="play" size={14} />
        </button>
      </div>
    </article>
  );
}

function AddGameDrawer({ mutate, onClose, onSaved }: {
  mutate: CatalogMutation;
  onClose: () => void;
  onSaved: (id: string) => void;
}) {
  return (
    <Drawer eyebrow="Library" title="Add game" onClose={onClose}>
      <GameForm mutate={mutate} onSaved={onSaved} />
    </Drawer>
  );
}
