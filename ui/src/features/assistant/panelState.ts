// Whether the panel is open: remembered, and changed from the Ask button, ⌘J and the event that
// opens it with a question already written. It also keeps where the focus goes.
import { useSyncExternalStore } from 'react';
import { KEYS, recall, remember } from './storage';
import { onSurface } from './surface';

/** Opens the panel; a `prompt` in its detail goes into the composer: `{detail: {prompt}}`. */
export const ASK_EVENT = 'shakedown:ask';

let open = recall(KEYS.open) === '1';
/** The person just opened it, so the composer takes the focus once it is there. */
let wantsFocus = false;
/** What had the focus when it opened, and whether to give it back now that it closed. */
let cameFrom: Element | null = null;
let givesBack = false;
const readers = new Set<() => void>();

export const isPanelOpen = () => open;

export function setPanelOpen(next: boolean): void {
  if (next && !open) cameFrom = document.activeElement;
  givesBack = !next && onSurface(document.activeElement);
  wantsFocus = next;
  open = next;
  remember(KEYS.open, next ? '1' : null);
  readers.forEach((r) => r());
}

export const togglePanel = () => setPanelOpen(!open);

/** Whether the composer should take the focus now; true once each time the person opens the panel. */
export function takeFocusRequest(): boolean {
  const wanted = wantsFocus;
  wantsFocus = false;
  return wanted;
}

/** After the panel closed with the focus in it: gives the focus back to what had it before. */
export function giveFocusBack(): void {
  if (givesBack && cameFrom instanceof HTMLElement && cameFrom.isConnected) cameFrom.focus();
  givesBack = false;
}

export function onPanelChange(reader: () => void): () => void {
  readers.add(reader);
  return () => { readers.delete(reader); };
}

export const usePanelOpen = () => useSyncExternalStore(onPanelChange, isPanelOpen);
