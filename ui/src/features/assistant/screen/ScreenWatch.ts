// Follows what happens on the page, outside the assistant: pages opened, things clicked, text
// selected, requests that failed and error toasts. Kept in memory only, bounded, and never from a
// page or form for keys and tokens (privacy.ts).
import { type Failure, onFailure } from '@/api/failures';
import { onScreen } from '@/hooks/useOnScreen';
import type { Screen } from '@/model/assistant';
import { byAssistant } from '../hands/acting';
import { onSurface } from '../surface';
import { MAX_RECENT, MAX_SELECTION, buildScreen, entry } from './buildScreen';
import { clickName } from './clickName';
import { inPrivateForm, isPrivateCall, isPrivatePage, touchesPrivateForm } from './privacy';

export const FAILURES_FOR = 2 * 60_000;
export const TOASTS_FOR = 60_000;
/** More problems than are ever sent, so that the newest distinct ones are there. */
const MAX_KEPT = 50;

interface Problem { text: string; until: number }

/** Whether `el` is drawn; true where the browser can't tell. */
const isDrawn = (el: Element) => el.checkVisibility?.() ?? true;

/** The text of the first heading the page shows. */
export function heading(): string {
  const all = [...document.querySelectorAll('h1')];
  return all.find((h) => !onSurface(h) && isDrawn(h))?.textContent ?? '';
}

/** The errors the page shows in place. */
function alerts(): string[] {
  const all = [...document.querySelectorAll('[role="alert"]')];
  return all.filter((a) => !onSurface(a) && !inPrivateForm(a) && isDrawn(a)).map((a) => a.textContent ?? '');
}

/** The page's selected text: null when it isn't one to take (none, the assistant's, in a field, in a private form). */
function selectedText(): string | null {
  const s = document.getSelection();
  if (!s || s.isCollapsed || !s.rangeCount || onSurface(s.anchorNode) || onSurface(s.focusNode)) return null;
  if (document.activeElement?.matches('input, textarea, select, [contenteditable]:not([contenteditable="false"])')) return null;
  return touchesPrivateForm(s.getRangeAt(0)) ? null : s.toString().trim().slice(0, MAX_SELECTION) || null;
}

export class ScreenWatch {
  private pathname = '';
  private search = '';
  private recent: string[] = [];
  private problems: Problem[] = [];
  private selection = '';
  /** The selection was kept when the person turned to the assistant; the browser's own is gone. */
  private kept = false;
  private lastPress: EventTarget | null = null;
  private readonly readers = new Set<() => void>();
  private readonly toasts = new Set<string | number>();

  /** `shared`: whether the person shares the screen. Until they do, nothing that happens is kept. */
  constructor(private shared = true) {}

  /** The person turned sharing on or off. What was kept goes, also the part from before. */
  share(on: boolean) {
    this.shared = on;
    [this.recent, this.problems] = [[], []];
    this.clearSelection();
  }

  subscribe = (reader: () => void): (() => void) => {
    this.readers.add(reader);
    return () => { this.readers.delete(reader); };
  };

  getSelection = () => this.selection;

  clearSelection = () => {
    this.kept = false;
    this.setSelection('');
  };

  private setSelection(text: string) {
    if (text === this.selection) return;
    this.selection = text;
    this.readers.forEach((r) => r());
  }

  /** Nothing of what happens now is kept: it isn't shared, or the page is private. */
  private get keepsNothing() { return !this.shared || isPrivatePage(this.pathname); }

  private did(what: string) {
    this.recent = [...this.recent, entry(what)].slice(-MAX_RECENT);
  }

  private saw(text: string, ms: number, now: number) {
    this.problems = [...this.problems.filter((p) => p.until > now && p.text !== text), { text, until: now + ms }].slice(-MAX_KEPT);
  }

  /** The page is now at this address. `assistantOpened`: the assistant opened it, so the person didn't. */
  moved(pathname: string, search: string, assistantOpened = false) {
    const opened = pathname !== this.pathname;
    [this.pathname, this.search] = [pathname, search];
    if (!opened) return;
    if (this.shared && !assistantOpened) this.did(`opened ${isPrivatePage(pathname) ? pathname : pathname + search}`);
    this.clearSelection();
  }

  /** A click; the assistant's own is not something the person did. */
  clicked = (e: Event) => {
    if (this.keepsNothing || byAssistant(e)) return;
    const name = clickName(e.target);
    if (name) this.did(`clicked "${name}"`);
  };

  pressed = (e: Event) => { if (!byAssistant(e)) this.lastPress = e.target; };

  /**
   * Takes a new selection. One that just went because the person turned to the assistant is kept
   * (a click there clears the browser's own); one they cleared on the page goes.
   */
  selected = () => {
    if (this.keepsNothing) return;
    const text = selectedText();
    if (text) { this.kept = false; this.setSelection(text); return; }
    const toAssistant = onSurface(document.activeElement) || onSurface(this.lastPress) || onSurface(document.getSelection()?.anchorNode ?? null);
    if (toAssistant) this.kept = true;
    else if (!this.kept) this.setSelection('');
  };

  failed = (f: Failure) => {
    if (this.keepsNothing || isPrivateCall(f.path) || f.path.startsWith('/api/assistant')) return;
    this.saw(`${f.method} ${f.path}: ${f.message}`, FAILURES_FOR, Date.now());
  };

  /** A toast on screen; only errors and warnings count, each once. */
  toasted(toast: { id: string | number; type?: string; title?: unknown; description?: unknown }) {
    if (this.toasts.has(toast.id)) return;
    this.toasts.add(toast.id);
    if (this.keepsNothing || (toast.type !== 'error' && toast.type !== 'warning')) return;
    const text = [toast.title, toast.description].filter((t) => typeof t === 'string').join(': ');
    this.saw(text, TOASTS_FOR, Date.now());
  }

  /** What a question sent now would take along. */
  read(on: boolean): Screen {
    const now = Date.now();
    return buildScreen({
      pathname: this.pathname, search: this.search, title: heading(), details: onScreen(), selection: this.selection,
      problems: [...this.problems.filter((p) => p.until > now).map((p) => p.text), ...alerts()], recent: this.recent,
    }, on);
  }

  /** Starts listening; returns how to stop. */
  start(): () => void {
    const how = { capture: true, passive: true };
    const stopFailures = onFailure(this.failed);
    document.addEventListener('click', this.clicked, how);
    document.addEventListener('pointerdown', this.pressed, how);
    document.addEventListener('selectionchange', this.selected);
    return () => {
      stopFailures();
      document.removeEventListener('click', this.clicked, how);
      document.removeEventListener('pointerdown', this.pressed, how);
      document.removeEventListener('selectionchange', this.selected);
    };
  }
}
