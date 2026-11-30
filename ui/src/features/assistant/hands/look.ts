// Reads the page into a `Look`: its headings, text and controls, in the order shown, bounded and
// without secrets. A control's text is its name, so it is never also a line.
import type { Control, Look } from '@/model/assistant';
import { heading } from '../screen/ScreenWatch';
import { isPrivatePage, redact } from '../screen/privacy';
import { UNTOUCHED, controlOf, lineOf } from './controls';
import { unsaved } from './unsaved';
import { place } from './where';

export const MAX_LOOK = 14_000;
export const MAY_BE_LOADING = 'The page may still be loading.';

/** What the panel's sheet sets on the page: the page is still there to read. */
export const DOCK_PAGE = 'data-dock-page';

const SKIPPED_TAGS = new Set(['SCRIPT', 'STYLE', 'TEMPLATE', 'NOSCRIPT', 'svg', 'IFRAME', 'OPTION', 'DATALIST']);
const BLOCKS = new Set(['P', 'DIV', 'LI', 'TR', 'SECTION', 'ARTICLE', 'HEADER', 'FOOTER', 'MAIN', 'NAV', 'ASIDE', 'FORM', 'FIELDSET',
  'LEGEND', 'UL', 'OL', 'DL', 'DT', 'DD', 'PRE', 'BLOCKQUOTE', 'TABLE', 'THEAD', 'TBODY', 'CAPTION', 'FIGCAPTION', 'BR', 'HR', 'DETAILS']);
const CELLS = new Set(['TD', 'TH']);

const holdsPassword = (el: Element) => el.querySelector('input[type="password" i]') !== null;

/** Whether `el` is drawn; the browser's own answer where it has one. `display: contents` has no box, but its children do. */
function isDrawn(el: Element): boolean {
  if (el instanceof HTMLElement && el.hidden) return false;
  const style = getComputedStyle(el);
  if (style.display === 'contents') return true;
  if (typeof el.checkVisibility === 'function') return el.checkVisibility({ checkVisibilityCSS: true, visibilityProperty: true });
  return style.display !== 'none' && style.visibility !== 'hidden';
}

/** Parts that are left out with all they hold. */
function isLeftOut(el: Element): boolean {
  if (SKIPPED_TAGS.has(el.tagName) || el.hasAttribute('data-assistant') || el.getAttribute('aria-hidden') === 'true') return true;
  if (el.hasAttribute('inert') && !el.hasAttribute(DOCK_PAGE)) return true;
  if (el.matches(UNTOUCHED) || (el.tagName === 'FORM' && holdsPassword(el))) return true;
  return !isDrawn(el);
}

/** Whether `el` can be read and used: drawn, not left out, and not in a part that is. */
export function isReadable(el: Element): boolean {
  for (let at: Element | null = el; at && at !== document.body; at = at.parentElement) if (isLeftOut(at)) return false;
  return true;
}

/** The open modal dialog that is all that is read, if there is one; the assistant's own is not one. */
function modal(): Element | null {
  const open = [...document.querySelectorAll('[aria-modal="true"], [role="alertdialog"]')];
  return open.reverse().find(isReadable) ?? null;
}

/** Whether an open modal dialog hides `el` from the person: only the dialog is read, and only it is used. */
export function isBehindDialog(el: Element): boolean {
  const open = modal();
  return open !== null && !open.contains(el);
}

/** A heading's level; null for anything else. */
function levelOf(el: Element): number | null {
  const tag = /^H([1-6])$/.exec(el.tagName)?.[1];
  if (tag) return Number(tag);
  return el.getAttribute('role') === 'heading' ? Math.min(6, Math.max(1, Number(el.getAttribute('aria-level')) || 2)) : null;
}

class Reader {
  lines: string[] = [];
  controls: Control[] = [];
  cut = false;
  private size = 0;
  private text = '';
  /** A new cell began on this line: its first words come after a separator. */
  private cell = false;
  /** In a label: its words are a control's name. */
  private quiet = 0;

  add(line: string, control?: Control) {
    if (!line || this.cut) return;
    if (this.size + line.length + 1 > MAX_LOOK) { this.cut = true; return; }
    this.size += line.length + 1;
    this.lines.push(line);
    if (control) this.controls.push(control);
  }

  private flush() {
    this.add(redact(this.text.replace(/\s+/g, ' ').trim()));
    this.text = '';
    this.cell = false;
  }

  private words(text: string) {
    if (this.quiet) return;
    if (this.cell && text.trim()) { this.text += ' · '; this.cell = false; }
    this.text += text;
  }

  private element(el: Element) {
    const control = controlOf(el);
    if (control) { this.flush(); this.add(lineOf(el, control), control); return; }
    const level = levelOf(el);
    const block = level !== null || BLOCKS.has(el.tagName);
    if (block) this.flush();
    if (level) this.text = `${'#'.repeat(level)} `;
    else if (CELLS.has(el.tagName) && this.text.trim()) this.cell = true;
    this.inside(el);
    if (block) this.flush();
  }

  /** What `el` holds. A label's words are its control's name, so they aren't read twice. */
  private inside(el: Element) {
    const quiet = el instanceof HTMLLabelElement && el.control !== null;
    if (quiet) this.quiet++;
    this.walk(el);
    if (quiet) this.quiet--;
  }

  walk(node: Node) {
    for (const child of node.childNodes) {
      if (this.cut) return;
      if (child instanceof Text) { this.words(child.data); continue; }
      if (child instanceof Element && !isLeftOut(child)) this.element(child);
    }
  }

  end() { this.flush(); }
}

/** The address, without a key a query may hold. */
const path = () => redact(`${place().pathname}${place().search}`);

/** Only the path, for a page the person doesn't share. */
export const pathOnly = (): Look => ({ path: path(), title: '', lines: [], controls: [], dirty: false, cut: false });

/** What the page shows now. `loading`: it didn't settle in time. On a page about keys, only its path and title. */
export function look(loading = false): Look {
  const title = redact(heading() || document.title).slice(0, 200);
  if (isPrivatePage(place().pathname)) return { ...pathOnly(), title, dirty: unsaved() };
  const reader = new Reader();
  if (loading) reader.add(MAY_BE_LOADING);
  reader.walk(modal() ?? document.body);
  reader.end();
  return { path: path(), title, lines: reader.lines, controls: reader.controls, dirty: unsaved(), cut: reader.cut };
}
