// Does the steps of one call, in order, and stops at the first that can't be done safely. Right
// before each step the control is found again and checked: still there, shown, enabled, the same
// role, name, value and row, and allowed without a yes, or agreed to.
import type { Control, Step } from '@/model/assistant';
import { KEYS, controlOf, isDisabled, stepKind } from './controls';
import { choose, click, fill, press } from './dispatch';
import { isBehindDialog, isReadable } from './look';
import { flash } from './marks';
import { elementOf } from './refs';
import { SETTLE_MAX_MS, settle } from './settle';
import { unsaved } from './unsaved';
import { isLocked, place } from './where';

export const MAX_STEPS = 10;
/**
 * How long all steps may wait for the page to settle between them. With the waits before and
 * after (at most `SETTLE_MAX_MS` each), the result reaches shaked within its 30 seconds.
 */
export const STEPS_SETTLE_MS = 15_000;

export const LOCKED = 'Nothing can be done on this page by the assistant: it holds keys or the assistant’s own permissions. Point at what the person should do instead.';
export const UNWARNED = 'The page has unsaved changes, and the person was not warned that they may be lost. Nothing was done. Ask again, or let the person save first.';
export const STOPPED = 'Stopped before the next step: the answer ended.';

/**
 * What a call runs with: the person's yes, the card's warning, and whether it is still wanted.
 * `onStep` hears how many steps are surely done, after each.
 */
export interface Job { agreed: boolean; warned: boolean; signal: AbortSignal; onStep?: (done: number) => void }

/** Why a step wasn't done. `tried`: it had begun, so it may have had an effect. */
interface Failed { error: string; tried: boolean }

export interface Done extends Partial<Failed> { done: number }

const said = (c: Pick<Control, 'role' | 'name'>) => `${c.role} ${JSON.stringify(c.name)}`;

/** Why the control `step` names, found at `el`, can't be used now; null when it can. `value`: what it should hold. */
function problem(el: Element, step: Step, value: string): string | null {
  const c = step.control;
  if (!isReadable(el)) return `${c.ref} (${said(c)}) is hidden now. Look again.`;
  if (isBehindDialog(el)) return `${c.ref} (${said(c)}) is behind an open dialog now. Look again.`;
  const now = controlOf(el);
  if (!now) return `${c.ref} is no longer a control. Look again.`;
  if (now.role !== c.role || now.name !== c.name || now.near !== c.near) return `${c.ref} changed: it is now ${said(now)}${now.near ? ` in “${now.near}”` : ''}. Look again.`;
  if (now.value !== value) return `${c.ref} (${said(c)}) now holds ${JSON.stringify(now.value)}. Look again.`;
  return isDisabled(el) ? `${c.ref} (${said(c)}) is disabled.` : null;
}

function perform(el: Element, step: Step) {
  const value = step.value ?? '';
  switch (step.do) {
    case 'click': return click(el);
    case 'fill': return fill(el, value);
    case 'choose': return choose(el, value);
    case 'press':
      if (!KEYS.includes(value)) throw new Error(`it can press only ${KEYS.join(', ')}`);
      return press(el, value);
  }
}

/** The element of step `s` when it may be done now, else why not. */
function checked(s: Step, job: Job, dirty: boolean, values: Map<string, string>): Element | string {
  if (isLocked(place().pathname)) return LOCKED;
  const el = elementOf(s.control.ref);
  if (!el) return `${s.control.ref} (${said(s.control)}) is no longer on the page. Look again.`;
  // shaked may send an empty value as null.
  const wrong = problem(el, s, values.get(s.control.ref) ?? (s.control.value as string | null) ?? '');
  if (wrong) return wrong;
  const asks = dirty || stepKind(el, s.control.role, s.do, s.value) === 'asks';
  return asks && !job.agreed ? `${s.control.ref} (${said(s.control)}) needs the person’s yes for this step. Nothing more was done.` : el;
}

/** One step, checked right before it. Returns its element when done, else why it wasn't. */
function step(s: Step, job: Job, dirty: boolean, values: Map<string, string>): Element | Failed {
  const el = checked(s, job, dirty, values);
  if (typeof el === 'string') return { error: el, tried: false };
  flash(el);
  try {
    perform(el, s);
  } catch (e) {
    const why = e instanceof Error ? e.message : String(e);
    return { error: `${s.control.ref} (${said(s.control)}): ${why.replace(/\.?$/, '.')}`, tried: true };
  }
  return el;
}

/** Does `steps` in order: how many were done, and why the next one wasn't. */
export async function runSteps(steps: Step[], job: Job): Promise<Done> {
  if (steps.length > MAX_STEPS) return { done: 0, error: `At most ${MAX_STEPS} steps at once.`, tried: false };
  const dirty = unsaved();
  if (dirty && !job.warned) return { done: 0, error: UNWARNED, tried: false };
  // What each control holds after a step of this call: what was typed, chosen, or turned on or off.
  const values = new Map<string, string>();
  const until = Date.now() + STEPS_SETTLE_MS;
  for (const [done, s] of steps.entries()) {
    if (job.signal.aborted) return { done, error: STOPPED, tried: false };
    const el = step(s, job, dirty, values);
    if (!(el instanceof Element)) return { done, ...el };
    job.onStep?.(done + 1);
    await settle(job.signal, undefined, Math.min(SETTLE_MAX_MS, Math.max(0, until - Date.now())));
    const after = el.isConnected ? controlOf(el) : null;
    if (after) values.set(s.control.ref, after.value);
  }
  return { done: steps.length };
}
