// Does what a person's hand would, with the events a browser sends for it. The app's components
// need them all: Radix tabs and menus open on pointer and mouse down, React's controlled fields hear
// only a value set through the native setter followed by an input event, and a select hears change.
import { onSurface } from '../surface';

const PRESSABLE = 'a[href], button, summary, [role="button"], [role="link"], [role="menuitem"], [role="menuitemcheckbox"], '
  + '[role="menuitemradio"], [role="option"], [role="checkbox"], [role="radio"], [role="switch"], [role="treeitem"]';

const Pointer = typeof PointerEvent === 'function' ? PointerEvent : MouseEvent;

/** Sends one mouse or pointer event at the middle of `el`; false when the page prevented its default. */
function fire(el: Element, type: string): boolean {
  const box = el.getBoundingClientRect();
  const init = {
    bubbles: true, cancelable: true, composed: true, button: 0, buttons: type.endsWith('down') ? 1 : 0, detail: 1,
    clientX: box.left + box.width / 2, clientY: box.top + box.height / 2, pointerId: 1, pointerType: 'mouse', isPrimary: true,
  };
  const Kind = type.startsWith('pointer') ? Pointer : MouseEvent;
  return el.dispatchEvent(new Kind(type, init));
}

/** Moves the focus as a press would: the element, or the closest that can take it. */
function focusOn(el: Element) {
  const target = el.closest<HTMLElement>('a[href], button, input, select, textarea, summary, [tabindex], [contenteditable="true"]');
  target?.focus({ preventScroll: true });
}

/** Whether something else of the page is on top of the middle of `el`, where the person would press. False where the browser can't tell. */
function isCovered(el: Element): boolean {
  if (typeof document.elementFromPoint !== 'function') return false;
  const box = el.getBoundingClientRect();
  const top = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
  return top !== null && !el.contains(top) && !onSurface(top);
}

export function click(el: Element): void {
  el.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  if (isCovered(el)) throw new Error('something else on the page covers it. Look again');
  fire(el, 'pointerover');
  fire(el, 'pointermove');
  // A pressed pointer whose default is prevented sends no mouse events, as in a browser.
  const down = fire(el, 'pointerdown');
  if (down && fire(el, 'mousedown')) focusOn(el);
  fire(el, 'pointerup');
  if (down) fire(el, 'mouseup');
  fire(el, 'click');
}

const nativeValue = (el: HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement) =>
  Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el) as object, 'value')?.set;

function changed(el: Element) {
  el.dispatchEvent(new Event('input', { bubbles: true }));
  el.dispatchEvent(new Event('change', { bubbles: true }));
}

/** Whether the person can't type into or change `el`. */
const isReadOnly = (el: Element) =>
  ((el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) && el.readOnly) || el.closest('[aria-readonly="true"]') !== null;

/** Types `value` into a field, in place of what it held. */
export function fill(el: Element, value: string): void {
  if (isReadOnly(el)) throw new Error('it is read-only');
  el.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  focusOn(el);
  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) nativeValue(el)?.call(el, value);
  else if (el instanceof HTMLElement && el.isContentEditable) el.textContent = value;
  else throw new Error('only a text field can be filled. Click it instead');
  changed(el);
}

/**
 * Picks the option of a list that shows `value`: by the words the person sees, never by a hidden
 * value, and only when they name one option.
 */
export function choose(el: Element, value: string): void {
  if (!(el instanceof HTMLSelectElement)) throw new Error('only a drop-down list can be chosen from. Click it, then click the option');
  if (isReadOnly(el)) throw new Error('it is read-only');
  const offered = [...el.options].filter((o) => !o.disabled);
  const matching = offered.filter((o) => o.label.trim().toLowerCase() === value.trim().toLowerCase());
  if (matching.length > 1) throw new Error(`${matching.length} options read ${JSON.stringify(value)}, so it can’t tell which is meant`);
  const [option] = matching;
  if (!option) throw new Error(`it has no option ${JSON.stringify(value)}. It offers ${offered.map((o) => JSON.stringify(o.label.trim())).slice(0, 20).join(', ')}`);
  el.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  focusOn(el);
  nativeValue(el)?.call(el, option.value);
  changed(el);
}

function key(el: Element, type: string, name: string): boolean {
  return el.dispatchEvent(new KeyboardEvent(type, { key: name, code: name, bubbles: true, cancelable: true, composed: true }));
}

/** Presses `name` on `el`. Enter on something pressable that didn't take the key presses it, as a browser does. */
export function press(el: Element, name: string): void {
  focusOn(el);
  const target = el.ownerDocument.activeElement && el.contains(el.ownerDocument.activeElement) ? el.ownerDocument.activeElement : el;
  const taken = !key(target, 'keydown', name);
  if (!taken && name === 'Enter' && el.matches(PRESSABLE)) fire(el, 'click');
  key(target, 'keyup', name);
}
