import { useId, useState } from "react";

import { useWorkspaceSafety } from "../../app/WorkspaceSafety";
import { btn, FieldHint, Label, Message } from "../../components/ui";
import { messageOf } from "../../services/errors";

/**
 * Opens a native file dialog under the workspace lock and keeps a failure
 * next to the control that asked for it.
 */
export function usePicker(pick: (() => Promise<string | null>) | undefined, onPicked: (path: string) => void) {
  const safety = useWorkspaceSafety();
  const [error, setError] = useState<string | null>(null);
  const browse = pick && (async () => {
    setError(null);
    try {
      const selected = await safety.run(pick);
      if (selected) onPicked(selected);
    } catch (cause) {
      setError(messageOf(cause));
    }
  });
  return { browse, error };
}

/**
 * Labelled path input. With `pick`, a Browse button fills it from a native
 * dialog; `onPick` handles a picked path differently from typing, if needed.
 */
export function PathPicker({ label, hint, value, onChange, pick, onPick, placeholder, required, disabled }: {
  label: string;
  hint?: React.ReactNode;
  value: string;
  onChange: (value: string) => void;
  pick?: () => Promise<string | null>;
  onPick?: (path: string) => void;
  placeholder?: string;
  required?: boolean;
  disabled?: boolean;
}) {
  const id = useId();
  const picker = usePicker(pick, onPick ?? onChange);
  return (
    <div className="grid gap-8 min-w-0">
      <Label as="label" htmlFor={id}>{label}</Label>
      <span className="grid grid-cols-[minmax(0,1fr)_auto] gap-2">
        <input id={id} value={value} required={required} disabled={disabled} placeholder={placeholder} onChange={(event) => onChange(event.target.value)} />
        {picker.browse && <button className={btn()} type="button" aria-label={`Browse for ${label.toLowerCase()}`} disabled={disabled}
          onClick={() => void picker.browse?.()}>Browse</button>}
      </span>
      {hint && <FieldHint>{hint}</FieldHint>}
      {picker.error && <Message tone="error" alert>{picker.error}</Message>}
    </div>
  );
}
