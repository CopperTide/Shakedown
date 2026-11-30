// Whether the page holds work the person could lose: the page says so (`useUnsaved`), or they
// changed a field, other than a search field, since the path changed or that form was submitted.
// A dialog or form that closed took its draft with it: there is nothing left there to lose.
import { UNSAVED, onScreen } from '@/hooks/useOnScreen';
import { onSurface } from '../surface';
import { byAssistant } from './acting';

const FIELDS = 'input, textarea, select, [contenteditable]:not([contenteditable="false"])';
const HOLDERS = 'form, [role="dialog"], [role="alertdialog"]';

/** The forms and dialogs the person changed a field in; the page itself for a field outside them. */
const changed = new Set<Element | Document>();

/** A change the person made: the assistant's own is not their work. */
function onChange(e: Event) {
  const el = e.target;
  if (byAssistant(e) || !(el instanceof Element) || onSurface(el) || !el.matches(FIELDS)) return;
  if (el.matches('input[type="search" i], [role="searchbox"]')) return;
  changed.add(el.closest(HOLDERS) ?? document);
}

function onSubmit(e: Event) {
  if (e.target instanceof Element) changed.delete(e.target);
}

/** Starts listening; returns how to stop. */
export function watchChanges(): () => void {
  const how = { capture: true, passive: true };
  document.addEventListener('input', onChange, how);
  document.addEventListener('change', onChange, how);
  document.addEventListener('submit', onSubmit, how);
  return () => {
    document.removeEventListener('input', onChange, how);
    document.removeEventListener('change', onChange, how);
    document.removeEventListener('submit', onSubmit, how);
  };
}

/** Another page: what was typed on the last one is gone or saved. */
export const forgetChanges = () => changed.clear();

const prefix = `${UNSAVED}: `;

const holdsWork = (c: Element | Document) => c === document || (c as Element).isConnected;

export const unsaved = () => [...changed].some(holdsWork) || onScreen().some((l) => l.startsWith(prefix));
