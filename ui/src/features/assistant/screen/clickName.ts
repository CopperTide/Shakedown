// What to call something the person clicked: the nearest control's label, else its own words. The
// value of a field is never read, not even the text of one inside a row that was clicked.
import { onSurface } from '../surface';
import { inPrivateForm } from './privacy';

const NAMED = 'button, a[href], summary, tr, [role="button"], [role="link"], [role="tab"], [role="row"], [role="option"], '
  + '[role="menuitem"], [role="menuitemcheckbox"], [role="menuitemradio"], [role="radio"], [role="switch"], [role="treeitem"]';
const FIELD = 'input, textarea, select, [contenteditable]:not([contenteditable="false"]), [role="textbox"], [role="combobox"]';
const SKIPPED = `${FIELD}, script, style, svg, [aria-hidden="true"]`;
const MAX_NAME = 80;

/** The words of `el`, one space between its parts, without what any field in it holds. */
export function wordsOf(el: Element): string {
  let out = '';
  for (const node of el.childNodes) {
    if (out.length > MAX_NAME * 2) break;
    if (node instanceof Text) out += ` ${node.data}`;
    else if (node instanceof Element && !node.matches(SKIPPED)) out += ` ${wordsOf(node)}`;
  }
  return out.replace(/\s+/g, ' ').trim();
}

/** The name of what a click on `target` was on, at most 80 characters; null when there is none to give. */
export function clickName(target: EventTarget | null): string | null {
  if (!(target instanceof Element) || onSurface(target) || target.closest(FIELD)) return null;
  const el = target.closest(NAMED);
  if (!el || inPrivateForm(el)) return null;
  const name = el.getAttribute('aria-label')?.trim() || wordsOf(el);
  return name ? name.slice(0, MAX_NAME).trim() : null;
}
