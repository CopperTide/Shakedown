// Does what one request asks of the page, and says what came of it in words for the model: a
// look at the page once it has settled, how many steps were done, and why one wasn't.
import type { Control, UiDo, UiResult } from '@/model/assistant';
import { isPrivatePage } from '../screen/privacy';
import { asAssistant } from './acting';
import { type Job, runSteps } from './act';
import { controlOf } from './controls';
import { isBehindDialog, isReadable, look, pagePath, pathOnly } from './look';
import { getMarks, setMarks } from './marks';
import { elementOf } from './refs';
import { settle } from './settle';
import { unsaved } from './unsaved';
import { appPath, openPath, place } from './where';

export const NOT_SHARED = 'The person doesn’t share this page with the assistant, so it can’t see or use it. They can turn sharing on above the composer.';
export const NOT_APP_PATH = 'That is not a page of this app. Give a path such as /runs.';
export const ONLY_THE_PAGE = 'On this page the assistant can point only at the page as a whole, not at a control.';
export const NOT_PRESSED = 'The person closed the note without pressing Next.';
export const UNKNOWN = 'The page doesn’t know what to do with this request. Its version of Shakedown may be older.';
export const WOULD_LOSE = 'The page has unsaved changes, and the person didn’t agree to leave it. Nothing was opened.';
export const NO_PATH = 'The request didn’t say on which page it was planned, so nothing was done. Look again.';

/** `onWait`: a note now waits for the person, which may take minutes. */
export interface Run extends Job { shared: boolean; onWait?: () => void }

/**
 * Why what was planned on the page at `planned` (the look's path and query) can't be done here,
 * or null. The person agreed to it on that page: on another, the same control may be another thing.
 */
function elsewhere(planned: string | undefined): string | null {
  if (typeof planned !== 'string') return NO_PATH;
  const here = pagePath();
  return planned === here ? null : `The page is now ${here}, not ${planned} where this was planned, so nothing was done. Look again.`;
}

/** A look once the page has settled; it says so when it hasn't. */
async function settledLook(signal: AbortSignal, pathname?: string): Promise<UiResult> {
  const settled = await settle(signal, pathname);
  return { look: look(!settled) };
}

async function open(rawPath: string, run: Run): Promise<UiResult> {
  const path = appPath(rawPath);
  if (!path) return { error: NOT_APP_PATH };
  if (unsaved() && !(run.agreed && run.warned)) return { error: WOULD_LOSE };
  return asAssistant(async () => {
    openPath(path);
    if (!run.shared) { await settle(run.signal, path); return { look: pathOnly() }; }
    return settledLook(run.signal, path);
  });
}

async function act(d: Extract<UiDo, { act: unknown }>, run: Run): Promise<UiResult> {
  const away = elsewhere(d.act.path);
  if (away) return { done: 0, tried: false, error: away, ...(await settledLook(run.signal)) };
  const done = await asAssistant(() => runSteps(d.act.steps, run));
  return { ...done, ...(await settledLook(run.signal)) };
}

/** The element `c` names, while it is still that control. */
function pointedAt(c: Control): Element | string {
  const el = elementOf(c.ref);
  const now = el && isReadable(el) && !isBehindDialog(el) ? controlOf(el) : null;
  if (!el || !now || now.role !== c.role || now.name !== c.name) return `${c.ref} is no longer on the page as ${c.role} ${JSON.stringify(c.name)}. Look again.`;
  return el;
}

/** Resolves the note that waits; set while one does. */
let pressNext: ((pressed: boolean) => void) | null = null;

/** The person pressed Next (true) or closed the note. */
export function answerNote(pressed: boolean) {
  setMarks({ pointing: null });
  pressNext?.(pressed);
  pressNext = null;
}

/** Waits for Next. False when the note was closed, or the request withdrawn. */
function waitForNext(signal: AbortSignal): Promise<boolean> {
  return new Promise((done) => {
    pressNext = done;
    signal.addEventListener('abort', () => { if (pressNext === done) answerNote(false); }, { once: true });
  });
}

async function point(p: Extract<UiDo, { point: unknown }>['point'], run: Run): Promise<UiResult> {
  if (p.control && isPrivatePage(place().pathname)) return { error: ONLY_THE_PAGE };
  const el = p.control ? elsewhere(p.path) ?? pointedAt(p.control) : null;
  if (typeof el === 'string') return { error: el };
  setMarks({ pointing: { el, note: p.note, wait: p.wait } });
  if (!p.wait) return {};
  run.onWait?.();
  if (!(await waitForNext(run.signal))) return { error: NOT_PRESSED };
  return settledLook(run.signal);
}

/** Does `d`. The page isn't read or used unless the person shares it; it may still be opened. */
export async function perform(d: UiDo, run: Run): Promise<UiResult> {
  if (getMarks().pointing) answerNote(false);
  if ('open' in d) return open(d.open.path, run);
  if (!run.shared) return { error: NOT_SHARED, ...('act' in d ? { done: 0, tried: false } : {}) };
  if ('look' in d) return settledLook(run.signal);
  if ('act' in d) return act(d, run);
  if ('point' in d) return point(d.point, run);
  return { error: UNKNOWN };
}
