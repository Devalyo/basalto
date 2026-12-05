import { useEffect, useId, useRef, useState } from "react";

export type Tone = "ok" | "warn" | "bad" | "off" | "busy";

/** Square status colour per tone; busy pulses in ember. */
const TONE_BEFORE: Record<Tone, string> = {
  ok: "before:bg-ok", warn: "before:bg-warn", bad: "before:bg-bad", off: "before:bg-off",
  busy: "before:bg-ember before:animate-pulse-step",
};
const TONE_BG: Record<Exclude<Tone, "busy">, string> = { ok: "bg-ok", warn: "bg-warn", bad: "bg-bad", off: "bg-off" };

/** Mono uppercase label led by a coloured square, for states such as "Ready" or "Exited". */
export function statusClass(tone: Tone): string {
  return `inline-flex items-center gap-8 font-mono text-11 font-bold tracking-tag uppercase whitespace-nowrap before:content-[''] before:size-10 before:flex-none ${TONE_BEFORE[tone]}`;
}

export type ButtonVariant = "default" | "primary" | "warn" | "ghost" | "outline" | "danger" | "ink" | "link";
export type ButtonSize = "md" | "sm" | "lg";

const BUTTON_LOOK: Record<Exclude<ButtonVariant, "link">, string> = {
  default: "bg-block text-fg enabled:hover:bg-line",
  primary: "bg-ember text-ember-ink enabled:hover:bg-ember-hover disabled:bg-block disabled:text-dim disabled:opacity-100",
  warn: "bg-warn text-ember-ink enabled:hover:bg-warn-hover disabled:bg-block disabled:text-dim disabled:opacity-100",
  ghost: "bg-transparent text-fg enabled:hover:bg-raised",
  outline: "bg-transparent text-fg shadow-[inset_0_0_0_2px_var(--color-line)] enabled:hover:bg-raised",
  danger: "bg-transparent text-danger shadow-[inset_0_0_0_2px_var(--color-danger-ring)] enabled:hover:bg-error-bg",
  // On an ember surface, such as the running-preview banner.
  ink: "bg-ember-ink text-fg",
};
const BUTTON_SIZE: Record<ButtonSize, string> = {
  md: "min-h-44",
  sm: "min-h-36 text-13",
  lg: "min-h-56 text-16 font-stretch-112% tracking-[0.02em]",
};
/** An action shown as underlined text, for secondary choices such as "Compare backends". */
const LINK_BUTTON = "border-0 bg-transparent py-6 px-0 text-ash text-13 font-semibold underline decoration-line-strong underline-offset-4 enabled:hover:text-fg enabled:hover:decoration-fg";

/**
 * Utility classes for a button. Each variant and size sets its own colour,
 * padding and weight, so no two classes in the result compete for a property.
 * `extra` adds layout classes for one place, such as `w-full`. The `link`
 * variant has one size: it ignores `size`.
 */
export function btn(variant: ButtonVariant = "default", size: ButtonSize = "md", extra = ""): string {
  if (variant === "link") return [LINK_BUTTON, extra].filter(Boolean).join(" ");
  const weight = size === "lg" ? "font-extrabold" : variant === "primary" || variant === "warn" ? "font-bold" : "font-semibold";
  const padding = variant === "ghost" || size === "sm" ? "px-12" : "px-18";
  return [
    "inline-flex items-center justify-center gap-10 border-0 whitespace-nowrap no-underline",
    BUTTON_SIZE[size], padding, weight, BUTTON_LOOK[variant], extra,
  ].filter(Boolean).join(" ");
}

/** Square icon-only button: default (44 px, raised), small (32 px, quiet) or accent (ember). */
export function iconBtn(kind: "default" | "sm" | "accent" = "default"): string {
  const look = {
    default: "size-44 bg-raised text-fg enabled:hover:bg-block",
    sm: "size-32 bg-transparent text-ash enabled:hover:bg-block enabled:hover:text-fg",
    accent: "size-44 bg-ember text-ember-ink enabled:hover:bg-ember-hover disabled:bg-block disabled:text-dim disabled:opacity-100",
  }[kind];
  return `grid place-items-center p-0 border-0 flex-none ${look}`;
}

/** A bare coloured square, used before a game's preset or a backend's name. */
export function dotClass(tone: Exclude<Tone, "busy">): string {
  return `inline-block size-10 flex-none ${TONE_BG[tone]}`;
}

const ICONS = {
  games: <><rect x="2" y="6" width="20" height="12" /><line x1="6" y1="12" x2="10" y2="12" /><line x1="8" y1="10" x2="8" y2="14" /><line x1="15" y1="11" x2="15" y2="11.5" /><line x1="18" y1="13" x2="18" y2="13.5" /></>,
  presets: <><polygon points="12 2 2 7 12 12 22 7" /><polyline points="2 17 12 22 22 17" /><polyline points="2 12 12 17 22 12" /></>,
  shaders: <polygon points="12 2 21 7 21 17 12 22 3 17 3 7" />,
  preview: <><rect x="3" y="4" width="18" height="16" /><line x1="12" y1="4" x2="12" y2="20" /></>,
  backends: <><rect x="5" y="5" width="14" height="14" /><rect x="9" y="9" width="6" height="6" /><line x1="9" y1="2" x2="9" y2="5" /><line x1="15" y1="2" x2="15" y2="5" /><line x1="9" y1="19" x2="9" y2="22" /><line x1="15" y1="19" x2="15" y2="22" /><line x1="19" y1="9" x2="22" y2="9" /><line x1="19" y1="15" x2="22" y2="15" /><line x1="2" y1="9" x2="5" y2="9" /><line x1="2" y1="15" x2="5" y2="15" /></>,
  about: <><rect x="3" y="3" width="18" height="18" /><line x1="12" y1="11" x2="12" y2="17" /><line x1="12" y1="7" x2="12" y2="7.5" /></>,
  plus: <><line x1="12" y1="5" x2="12" y2="19" /><line x1="5" y1="12" x2="19" y2="12" /></>,
  search: <><circle cx="11" cy="11" r="7" /><line x1="21" y1="21" x2="16" y2="16" /></>,
  close: <><line x1="6" y1="6" x2="18" y2="18" /><line x1="18" y1="6" x2="6" y2="18" /></>,
  up: <polyline points="6 15 12 9 18 15" />,
  down: <polyline points="6 9 12 15 18 9" />,
  refresh: <><polyline points="21 4 21 10 15 10" /><path d="M19.5 15A8 8 0 1 1 18 6.3L21 10" /></>,
  folder: <polygon points="3 5 10 5 12 8 21 8 21 19 3 19" />,
  trash: <><polyline points="4 7 20 7" /><polyline points="6 7 7 21 17 21 18 7" /><polyline points="9 7 9 3 15 3 15 7" /></>,
} as const;

export type IconName = keyof typeof ICONS | "play" | "more";

export function Icon({ name, size = 18 }: { name: IconName; size?: number }) {
  if (name === "play") {
    return <svg className="flex-none" width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><polygon points="5 3 21 12 5 21" /></svg>;
  }
  if (name === "more") {
    return <svg className="flex-none" width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="4" y="11" width="3" height="3" /><rect x="10.5" y="11" width="3" height="3" /><rect x="17" y="11" width="3" height="3" /></svg>;
  }
  return (
    <svg className="flex-none" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="square" strokeLinejoin="miter" aria-hidden="true">
      {ICONS[name]}
    </svg>
  );
}

/** Fill of a block, from the page's ground upwards. */
type Surface = "ground" | "surface" | "raised";
const SURFACE: Record<Surface, string> = { ground: "bg-ground", surface: "bg-surface", raised: "bg-raised" };

const LABEL = "font-mono text-11 font-bold tracking-label uppercase text-ash";

/** Mono uppercase caption: a field's label, a section's heading, a card's metadata. `as` picks the element. */
export function Label({ as = "span", ...props }: {
  as?: "span" | "h2" | "label" | "dd" | "figcaption";
  id?: string;
  htmlFor?: string;
  children: React.ReactNode;
}) {
  const Element: React.ElementType = as;
  return <Element className={LABEL} {...props} />;
}

const HINT = "text-13 leading-[1.5] text-ash";

/** Secondary text in ash: one short explanation. `as="span"` keeps it inside a line. */
export function Hint({ as = "p", ...props }: { as?: "p" | "span"; role?: "status"; children: React.ReactNode }) {
  const Element: React.ElementType = as;
  return <Element className={HINT} {...props} />;
}

/** A scrolling page: its header, then its content in one column. */
export function Page({ header, children }: { header: React.ReactNode; children: React.ReactNode }) {
  return (
    <div className="flex-1 min-h-0 min-w-0 overflow-y-auto flex flex-col phone:overflow-visible">
      {header}
      <div className="pt-24 px-32 pb-40 flex flex-col gap-24 min-w-0 narrow:px-20">{children}</div>
    </div>
  );
}

type PageHeading =
  | { title: string; count?: number; heading?: never }
  | { heading: React.ReactNode; title?: never; count?: never };

/**
 * Top of a page: its name (and item count) on the left, its actions (children)
 * on the right. A page whose heading is more than a name, such as the preset
 * editor's name field, passes that as `heading` instead of `title`.
 */
export function PageHeader({ title, count, heading, children }: PageHeading & { children?: React.ReactNode }) {
  return (
    <header className="flex-none min-h-85 flex flex-wrap items-center justify-between gap-y-14 gap-x-20 py-20 px-32 border-b border-line narrow:px-20">
      <div className="flex items-baseline gap-14 min-w-0">
        {heading ?? <>
          <h1 className="text-34 leading-none font-extrabold font-stretch-125% tracking-[-0.01em]">{title}</h1>
          {count !== undefined && <span className="font-mono text-13 text-ash">{count}</span>}
        </>}
      </div>
      {children && <div className="flex flex-wrap items-center gap-2">{children}</div>}
    </header>
  );
}

export function Field({ label, hint, children }: { label: string; hint?: React.ReactNode; children: React.ReactNode }) {
  return (
    <label className="grid gap-8 min-w-0">
      <Label>{label}</Label>
      {children}
      {hint && <FieldHint>{hint}</FieldHint>}
    </label>
  );
}

/** Small print under a field's control. */
export function FieldHint({ children }: { children: React.ReactNode }) {
  return <span className="text-ash text-12 leading-[1.45]">{children}</span>;
}

export function StatusTag({ tone, children }: { tone: Tone; children: React.ReactNode }) {
  return <span className={statusClass(tone)} data-tone={tone}>{children}</span>;
}

export function Tag({ children, variant, title }: { children: React.ReactNode; variant?: "quiet"; title?: string }) {
  const look = variant === "quiet" ? "bg-raised text-ash" : "bg-block";
  return <span className={`inline-flex items-center gap-7 py-5 px-8 font-mono text-11 font-bold tracking-tag uppercase leading-[1.2] whitespace-nowrap ${look}`} title={title}>{children}</span>;
}

/** A block of related content on its own surface. */
export function Card({ as = "div", surface = "surface", ...props }: {
  as?: "div" | "section";
  surface?: Surface;
  role?: "status" | "alert";
  "aria-label"?: string;
  "aria-labelledby"?: string;
  children: React.ReactNode;
}) {
  const Element: React.ElementType = as;
  return <Element className={`flex flex-col gap-12 py-18 px-20 min-w-0 ${SURFACE[surface]}`} {...props} />;
}

/** Title of a card or section. */
export function CardTitle({ id, children }: { id?: string; children: React.ReactNode }) {
  return <h2 className="text-20 leading-[1.15] font-extrabold font-stretch-112%" id={id}>{children}</h2>;
}

/** One line with its two ends apart, such as a card's title and its status; wraps when narrow. */
export function SplitRow({ children }: { children: React.ReactNode }) {
  return <div className="flex justify-between items-center gap-12 flex-wrap">{children}</div>;
}

/** A row of a list: its text on the left, a control or status on the right. */
export function Row({ surface = "surface", children }: { surface?: Surface; children: React.ReactNode }) {
  return <div className={`flex items-center gap-14 min-h-64 py-10 pr-12 pl-16 min-w-0 ${SURFACE[surface]}`}>{children}</div>;
}

/** The text of a Row: its title and, below it, an optional detail. */
export function RowText({ as = "div", children }: { as?: "div" | "span"; children: React.ReactNode }) {
  const Element: React.ElementType = as;
  return <Element className="grid gap-4 flex-1 min-w-0">{children}</Element>;
}

/** A row's name, which tags may follow. `muted` greys it for something switched off. */
export function RowTitle({ muted = false, children }: { muted?: boolean; children: React.ReactNode }) {
  return <span className={`flex flex-wrap items-center gap-y-8 gap-x-10 font-bold text-15${muted ? " text-ash" : ""}`}>{children}</span>;
}

const DISCLOSURE_BODY = "grid gap-12 pt-4 pb-8 min-w-0";

/** What a <details className="disclosure"> shows below its summary. */
export function DisclosureBody({ children }: { children: React.ReactNode }) {
  return <div className={DISCLOSURE_BODY}>{children}</div>;
}

const DETAIL_LIST = "grid grid-cols-[150px_minmax(0,1fr)] gap-y-10 gap-x-16 m-0 text-13 [&_dt]:font-mono [&_dt]:text-11 [&_dt]:font-bold [&_dt]:tracking-tag [&_dt]:uppercase [&_dt]:text-ash [&_dt]:pt-2 [&_dd]:m-0 [&_dd]:min-w-0 [&_dd]:wrap-anywhere [&_dd_code]:block phone:grid-cols-1 phone:gap-4 phone:[&_dd]:mb-8";

/**
 * Terms and their values for technical details: two columns, one on a phone.
 * `disclosureBody` is for a list that is all a disclosure holds: it takes the
 * body's padding too. The body's `gap-12` does nothing there, because the
 * list's own `gap-y-10` and `gap-x-16` come later in the stylesheet.
 */
export function DetailList({ disclosureBody = false, children }: { disclosureBody?: boolean; children: React.ReactNode }) {
  return <dl className={disclosureBody ? `${DETAIL_LIST} ${DISCLOSURE_BODY}` : DETAIL_LIST}>{children}</dl>;
}

/** Preformatted text shown as received: licence notices, logs, generated files. */
export function Notice({ children }: { children: React.ReactNode }) {
  return <pre className="m-0 py-12 px-14 max-h-300 overflow-auto bg-ground text-fg-2 font-mono text-12 leading-[1.55] whitespace-pre-wrap wrap-anywhere">{children}</pre>;
}

const MESSAGE_LOOK = { info: "bg-raised text-fg-2", warn: "bg-warn-bg text-warn-fg", error: "bg-error-bg text-error-fg" } as const;

export function Message({ tone = "info", alert = false, children }: { tone?: "info" | "warn" | "error"; alert?: boolean; children: React.ReactNode }) {
  return (
    <div className={`flex flex-col gap-6 py-12 px-14 text-13 leading-[1.5] wrap-anywhere [&_ul]:m-0 [&_ul]:pl-18 [&_ul]:list-disc [&_strong]:text-inherit ${MESSAGE_LOOK[tone]}`}
      role={alert ? "alert" : undefined} data-tone={tone}>{children}</div>
  );
}

export function EmptyState({ title, detail }: { title: string; detail?: React.ReactNode }) {
  return (
    <div className="flex flex-col items-start gap-12 p-32 bg-surface">
      <CardTitle>{title}</CardTitle>
      {detail && <p className={`${HINT} max-w-[60ch]`}>{detail}</p>}
    </div>
  );
}

/** A labelled group for controls that a <label> must not wrap, such as button groups. */
export function FieldGroup({ label, hint, children }: { label: string; hint?: React.ReactNode; children: React.ReactNode }) {
  const id = useId();
  return (
    <div className="grid gap-8 min-w-0" role="group" aria-labelledby={id}>
      <Label id={id}>{label}</Label>
      {children}
      {hint && <FieldHint>{hint}</FieldHint>}
    </div>
  );
}

/** Pressed-button choice. The FieldGroup around it gives it a name. */
export function Segmented<T extends string>({ value, options, onChange, full = false, disabled = false }: {
  value: T;
  options: ReadonlyArray<{ value: T; label: string }>;
  onChange: (value: T) => void;
  full?: boolean;
  disabled?: boolean;
}) {
  return (
    <div className={`${full ? "flex" : "inline-flex"} flex-wrap gap-3 p-3 bg-raised max-w-full`}>
      {options.map((option) => (
        <button type="button" key={option.value} aria-pressed={option.value === value} disabled={disabled}
          className={`${full ? "flex-1 " : ""}min-h-38 px-12 whitespace-nowrap border-0 bg-transparent text-fg-2 text-13 font-medium enabled:hover:bg-block enabled:hover:text-fg aria-pressed:bg-fg aria-pressed:text-ground aria-pressed:font-bold`}
          onClick={() => { if (option.value !== value) onChange(option.value); }}>
          {option.label}
        </button>
      ))}
    </div>
  );
}

export function Switch({ checked, onChange, label, disabled = false }: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
  disabled?: boolean;
}) {
  return (
    <label className="relative inline-flex items-center gap-10 flex-none cursor-pointer">
      <input type="checkbox" className="peer absolute inset-0 size-full m-0 opacity-0 cursor-[inherit] z-1" aria-label={label} checked={checked} disabled={disabled}
        onChange={(event) => onChange(event.target.checked)} />
      <span aria-hidden="true" className="relative block w-44 h-24 bg-line flex-none after:content-[''] after:absolute after:top-4 after:left-4 after:size-16 after:bg-ash peer-checked:bg-ember peer-checked:after:left-24 peer-checked:after:bg-ember-ink peer-focus-visible:outline-2 peer-focus-visible:outline-ember peer-focus-visible:outline-offset-2 peer-disabled:opacity-45" />
    </label>
  );
}

const tabId = (base: string, tab: string) => `${base}-tab-${tab}`;
const panelId = (base: string) => `${base}-panel`;
const TAB_KEYS: Record<string, (index: number, count: number) => number> = {
  ArrowRight: (index, count) => (index + 1) % count,
  ArrowLeft: (index, count) => (index - 1 + count) % count,
  Home: () => 0,
  End: (_index, count) => count - 1,
};

/**
 * Tab list with a roving tabindex and manual activation: arrow keys, Home and
 * End move focus; Enter or Space opens the focused tab. Opening may ask to
 * discard a draft, so moving focus alone never switches tabs.
 */
export function Tabs<T extends string>({ id, label, tabs, active, onChange }: {
  id: string;
  label: string;
  tabs: ReadonlyArray<{ id: T; label: string }>;
  active: T;
  onChange: (tab: T) => void;
}) {
  function onKeyDown(event: React.KeyboardEvent<HTMLDivElement>) {
    const move = TAB_KEYS[event.key];
    const buttons = [...event.currentTarget.querySelectorAll<HTMLButtonElement>('[role="tab"]')];
    const index = buttons.indexOf(event.target as HTMLButtonElement);
    if (!move || index === -1) return;
    event.preventDefault();
    buttons[move(index, buttons.length)]?.focus();
  }
  return (
    <div className="flex gap-0 mt-20 px-24 border-b border-line" role="tablist" aria-label={label} onKeyDown={onKeyDown}>
      {tabs.map((tab) => {
        const selected = tab.id === active;
        return (
          <button type="button" role="tab" key={tab.id} id={tabId(id, tab.id)} className="inline-flex items-center gap-8 min-h-44 px-14 border-0 bg-transparent text-ash font-mono text-12 font-bold tracking-tag uppercase enabled:hover:text-fg aria-selected:text-fg aria-selected:shadow-[inset_0_-3px_0_var(--color-ember)]" aria-selected={selected}
            aria-controls={panelId(id)} tabIndex={selected ? 0 : -1} onClick={() => { if (!selected) onChange(tab.id); }}>
            {tab.label}
          </button>
        );
      })}
    </div>
  );
}

/** The single rendered panel of a Tabs list, labelled by the active tab. */
export function TabPanel({ id, active, children }: { id: string; active: string; children: React.ReactNode }) {
  return <div role="tabpanel" id={panelId(id)} aria-labelledby={tabId(id, active)}>{children}</div>;
}

/** Side drawer: eyebrow label, title, close button, optional tabs, then the body. */
export function Drawer<T extends string>({ eyebrow, title, onClose, tabs, children }: {
  eyebrow: React.ReactNode;
  title: string;
  onClose: () => void;
  tabs?: { label: string; items: ReadonlyArray<{ id: T; label: string }>; active: T; onChange: (tab: T) => void };
  children: React.ReactNode;
}) {
  const id = useId();
  return (
    <aside className="flex-[0_0_400px] min-w-0 flex flex-col overflow-y-auto bg-surface border-l-2 border-line [&>[role=tabpanel]]:flex-1 [&>[role=tabpanel]]:flex [&>[role=tabpanel]]:flex-col [&>[role=tabpanel]]:min-h-0 compact:basis-360 narrow:absolute narrow:inset-y-0 narrow:right-0 narrow:left-auto narrow:w-[min(400px,100%)] narrow:z-20 narrow:shadow-drawer" aria-labelledby={`${id}-title`}>
      <div className="flex justify-between items-start gap-12 pt-22 px-24 pb-0">
        <div className="grid gap-10 min-w-0 [&_h2]:wrap-anywhere">
          <Label>{eyebrow}</Label>
          <h2 className="text-30 leading-[1.02] font-extrabold font-stretch-125% tracking-[-0.005em]" id={`${id}-title`}>{title}</h2>
        </div>
        <button type="button" className={iconBtn()} aria-label="Close" onClick={onClose}><Icon name="close" size={16} /></button>
      </div>
      {tabs ? <>
        <Tabs id={id} label={tabs.label} tabs={tabs.items} active={tabs.active} onChange={tabs.onChange} />
        <TabPanel id={id} active={tabs.active}>{children}</TabPanel>
      </> : children}
    </aside>
  );
}

/**
 * Compact actions behind a "⋯" button: a disclosure of plain buttons that
 * closes on Escape, an outside click or after an action. While closed, the
 * items are hidden from everyone, assistive technology included.
 */
export function Menu({ label, children }: { label: string; children: React.ReactNode }) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const id = useId();
  useEffect(() => {
    if (!open) return;
    const outside = (event: PointerEvent) => { if (!root.current?.contains(event.target as Node)) setOpen(false); };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      if (root.current?.contains(document.activeElement)) trigger.current?.focus();
      setOpen(false);
    };
    document.addEventListener("pointerdown", outside);
    document.addEventListener("keydown", escape);
    return () => { document.removeEventListener("pointerdown", outside); document.removeEventListener("keydown", escape); };
  }, [open]);
  return (
    <div className="relative flex-none" ref={root}>
      <button type="button" ref={trigger} className={iconBtn()} aria-label={label} aria-expanded={open} aria-controls={id}
        onClick={() => setOpen((value) => !value)}>
        <Icon name="more" />
      </button>
      <div className="absolute right-0 top-[calc(100%+2px)] z-30 min-w-200 grid gap-2 p-4 bg-block shadow-pop" id={id} hidden={!open} onClick={() => { setOpen(false); trigger.current?.focus(); }}>
        {children}
      </div>
    </div>
  );
}

export function MenuItem({ danger = false, ...props }: React.ButtonHTMLAttributes<HTMLButtonElement> & { danger?: boolean }) {
  return <button type="button" className={`flex items-center gap-10 min-h-38 px-12 border-0 bg-transparent text-13 font-semibold text-left whitespace-nowrap enabled:hover:bg-line ${danger ? "text-danger" : "text-fg"}`} {...props} />;
}

export function deletionPrompt(name: string, consequence: string): string {
  return `Delete “${name}”?\n\n${consequence}`;
}

export function plural(count: number, one: string, many = `${one}s`) {
  return `${count} ${count === 1 ? one : many}`;
}

/** A position as two digits ("01"), for numbered steps and effects. */
export function pad(value: number): string {
  return String(value).padStart(2, "0");
}
