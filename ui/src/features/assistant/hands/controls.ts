// A control as the assistant sees it: its role, its accessible name, what it holds, its row, its
// state, and whether using it needs the person's yes. Worked out again right before each step.
import type { Control, ControlKind, StepDo } from '@/model/assistant';
import { wordsOf } from '../screen/clickName';
import { inPrivateForm, redact } from '../screen/privacy';
import { onSurface } from '../surface';
import { refOf } from './refs';
import { linkPath } from './where';

export const MAX_NAME = 80;
export const MAX_VALUE = 200;
export const MAX_NEAR = 120;

/** Roles the assistant can use. */
const ROLES = new Set(['button', 'link', 'tab', 'checkbox', 'radio', 'switch', 'menuitem', 'menuitemcheckbox', 'menuitemradio',
  'option', 'combobox', 'textbox', 'searchbox', 'slider', 'spinbutton', 'treeitem']);
const HOLDS_VALUE = new Set(['textbox', 'searchbox', 'combobox', 'spinbutton', 'slider']);
const INPUT_ROLES: Record<string, string> = {
  checkbox: 'checkbox', radio: 'radio', range: 'slider', number: 'spinbutton', search: 'searchbox',
  button: 'button', submit: 'button', reset: 'button', image: 'button',
};
/** Never read or used: they hold secrets or files, or nothing. */
export const UNTOUCHED = 'input[type="password" i], input[type="file" i], input[type="hidden" i]';
export const KEYS = ['Enter', 'Escape', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'];

const words = (text: string, max: number) => redact(text.replace(/\s+/g, ' ').trim()).slice(0, max).trim();

const TAG_ROLES: Record<string, string> = { BUTTON: 'button', SUMMARY: 'button', TEXTAREA: 'textbox', SELECT: 'combobox' };

const inputRole = (el: HTMLInputElement) =>
  (el.matches(UNTOUCHED) ? null : INPUT_ROLES[el.type] ?? (el.hasAttribute('list') ? 'combobox' : 'textbox'));

function implicitRole(el: Element): string | null {
  if (el instanceof HTMLAnchorElement) return el.hasAttribute('href') ? 'link' : null;
  if (el instanceof HTMLInputElement) return inputRole(el);
  if (Object.hasOwn(TAG_ROLES, el.tagName)) return TAG_ROLES[el.tagName];
  return el instanceof HTMLElement && el.isContentEditable && !el.parentElement?.isContentEditable ? 'textbox' : null;
}

/** The control's role, if it is one the assistant can use. */
export function roleOf(el: Element): string | null {
  const given = el.getAttribute('role')?.trim().split(/\s+/)[0];
  if (given) return ROLES.has(given) ? given : null;
  return implicitRole(el);
}

const isField = (el: Element) => el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement;

/** The text of the elements `ids` names (aria-labelledby), never from the assistant or a form for keys. */
function labelledBy(el: Element): string {
  const ids = el.getAttribute('aria-labelledby')?.split(/\s+/).filter(Boolean) ?? [];
  const named = ids.map((id) => document.getElementById(id)).filter((l): l is HTMLElement => l !== null && !onSurface(l) && !inPrivateForm(l));
  return named.map(wordsOf).join(' ');
}

/** What a field's labels say: `<label for>` and a label around it. */
function labels(el: Element): string {
  return isField(el) ? [...(el.labels ?? [])].map(wordsOf).join(' ') : '';
}

/** The words an input button shows: its value, else what the browser writes on it. */
function inputText(el: HTMLInputElement): string {
  if (el.type === 'image') return el.alt;
  const shown: Record<string, string> = { submit: 'Submit', reset: 'Reset', button: '' };
  return Object.hasOwn(shown, el.type) ? el.value || shown[el.type] : '';
}

/** The accessible name, as screen readers work it out for the cases this app has. */
export function nameOf(el: Element): string {
  const own = isField(el) ? '' : wordsOf(el);
  const placeholder = el.getAttribute('placeholder') ?? '';
  const shown = el instanceof HTMLInputElement ? inputText(el) : '';
  const found = [labelledBy(el), el.getAttribute('aria-label') ?? '', labels(el), shown, own, el.getAttribute('title') ?? '', placeholder]
    .find((t) => t.trim());
  return words(found ?? '', MAX_NAME);
}

const CHECKABLE = new Set(['checkbox', 'switch', 'radio', 'menuitemcheckbox', 'menuitemradio']);
const onOff = (said: string | null) => (said === 'mixed' ? 'mixed' : said === 'true' ? 'on' : 'off');

/** `on`, `off` or `mixed` for what can be checked or pressed; null for anything else. */
function stateOf(el: Element, role: string): string | null {
  const native = el instanceof HTMLInputElement && (el.type === 'checkbox' || el.type === 'radio') && !el.hasAttribute('aria-checked');
  if (native) return el.indeterminate ? 'mixed' : el.checked ? 'on' : 'off';
  if (CHECKABLE.has(role)) return onOff(el.getAttribute('aria-checked'));
  return role === 'button' && el.hasAttribute('aria-pressed') ? onOff(el.getAttribute('aria-pressed')) : null;
}

/** What a field holds, or whether a control is on or off: part of what the person agrees to. Empty for other controls. */
export function valueOf(el: Element, role: string): string {
  const state = stateOf(el, role);
  if (state) return state;
  if (el instanceof HTMLSelectElement) return words([...el.selectedOptions].map((o) => o.label).join(', '), MAX_VALUE);
  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) return HOLDS_VALUE.has(role) ? words(el.value, MAX_VALUE) : '';
  return HOLDS_VALUE.has(role) && el instanceof HTMLElement && el.isContentEditable ? words(el.textContent ?? '', MAX_VALUE) : '';
}

/** The text of its row or list item, without what fields hold. */
export function nearOf(el: Element): string {
  const row = el.parentElement?.closest('tr, [role="row"], li, [role="listitem"]');
  return row ? words(wordsOf(row), MAX_NEAR) : '';
}

const isSearch = (el: Element) => el.matches('input[type="search" i], [role="searchbox"]');

/** Whether pressing it can only change what is shown: a link in the app, a tab, a disclosure. */
function clickIsFree(el: Element, role: string): boolean {
  if (el instanceof HTMLAnchorElement) return role === 'link' && linkPath(el) !== null;
  if (role === 'tab' || el.tagName === 'SUMMARY') return true;
  return role === 'button' && (el.hasAttribute('aria-expanded') || el.hasAttribute('aria-haspopup'));
}

/**
 * Whether pressing `el` submits or resets a form: a button without another type is a submit
 * button, and a form may own it through its `form` attribute, from anywhere on the page.
 */
function submits(el: Element): boolean {
  const button = el instanceof HTMLButtonElement || el instanceof HTMLInputElement ? el : null;
  return !!button && ['submit', 'reset', 'image'].includes(button.type) && button.form !== null;
}

/** Whether a step needs the person's yes. Any other button may save, start or delete, and so may a form. */
export function stepKind(el: Element, role: string, what: StepDo, value = ''): ControlKind {
  if (submits(el)) return 'asks';
  const free = what === 'click' ? clickIsFree(el, role)
    : what === 'fill' ? isSearch(el)
      : what === 'press' ? value === 'Enter' && (role === 'tab' || (el instanceof HTMLAnchorElement && clickIsFree(el, role)))
        : false;
  return free ? 'free' : 'asks';
}

/** The kind the model is shown: of a fill for fields, of a click for the rest. */
const kindOf = (el: Element, role: string) => stepKind(el, role, HOLDS_VALUE.has(role) && !(el instanceof HTMLSelectElement) ? 'fill' : 'click');

/** The control `el` is, or null when it isn't one the assistant can use. */
export function controlOf(el: Element): Control | null {
  const role = roleOf(el);
  if (!role) return null;
  return { ref: refOf(el), role, name: nameOf(el), value: valueOf(el, role), near: nearOf(el), kind: kindOf(el, role) };
}

export function isDisabled(el: Element): boolean {
  return el.matches(':disabled') || el.closest('[aria-disabled="true"]') !== null;
}

const expanded = (el: Element) => (el.tagName === 'SUMMARY' ? String(!!el.closest('details')?.open) : el.getAttribute('aria-expanded'));

/** "(selected)", "(current)", "(expanded)" and the like, each with how it is told. Checked and pressed are the value. */
const STATES: [string, (el: Element) => boolean][] = [
  ['disabled', isDisabled],
  ['selected', (el) => el.getAttribute('aria-selected') === 'true' || (el instanceof HTMLOptionElement && el.selected)],
  // The open section, page or step of a list of them (`aria-current="page"`, as the app's navigation sets it).
  ['current', (el) => !['', 'false'].includes(el.getAttribute('aria-current') ?? '')],
  ['expanded', (el) => expanded(el) === 'true'],
  ['collapsed', (el) => expanded(el) === 'false'],
];

const states = (el: Element) => STATES.filter(([, is]) => is(el)).map(([state]) => state);

/** `[e9] link "Runs" → /runs`, `[e4] textbox "Name" = "Order desk" (disabled)`. */
export function lineOf(el: Element, c: Control): string {
  const to = el instanceof HTMLAnchorElement ? linkPath(el) : null;
  return [`[${c.ref}] ${c.role} ${JSON.stringify(c.name)}`, to && `→ ${redact(to)}`, c.value && `= ${JSON.stringify(c.value)}`, ...states(el).map((s) => `(${s})`)]
    .filter(Boolean).join(' ');
}
