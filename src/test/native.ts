/**
 * Stand-ins for the two native calls WorkspaceSafety makes in the desktop app:
 * the confirmation dialog and the window's close request. Call it in
 * `beforeEach`; `vi.restoreAllMocks()` removes it again.
 */
import { vi } from "vitest";

import { basalto } from "../services/basalto";

type CloseRequest = { preventDefault: () => void };

export function mockNativeShell() {
  let onClose: ((event: CloseRequest) => void | Promise<void>) | undefined;
  const confirm = vi.spyOn(basalto, "confirm").mockResolvedValue(false);
  vi.spyOn(basalto, "onCloseRequested").mockImplementation(async (handler) => {
    onClose = handler;
    return () => { onClose = undefined; };
  });
  return {
    /** The native dialog; it declines unless a test answers otherwise. */
    confirm,
    /** Whether the app is listening for the window's close request. */
    listening: () => onClose !== undefined,
    /** Asks to close the window, as its title-bar button does. */
    requestClose: async (event: CloseRequest) => { await onClose?.(event); },
  };
}
