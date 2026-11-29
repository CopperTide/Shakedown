// What a question takes along about the page: put together, bounded and kept private here, in one place.
import type { Screen } from '@/model/assistant';
import { isPrivatePage, redact } from './privacy';

const MAX_ENTRIES = 12;
const MAX_ENTRY = 300;
export const MAX_SELECTION = 1500;
export const MAX_RECENT = 10;

const cut = (text: string, max: number) => (text.length > max ? `${text.slice(0, max - 1)}…` : text);

/** One bounded line without secrets. */
export const entry = (text: string) => cut(redact(text.replace(/\s+/g, ' ').trim()), MAX_ENTRY);

/** The newest entries (the last ones), each one bounded; blank and repeated ones left out. */
export function entries(list: string[], max = MAX_ENTRIES): string[] {
  const lines = list.map(entry).filter(Boolean);
  return lines.filter((l, i) => lines.lastIndexOf(l) === i).slice(-max);
}

/** Things done, in order: doing the same thing again later is news, so repeats stay. */
const steps = (list: string[]) => list.map(entry).filter(Boolean).slice(-MAX_RECENT);

export interface Around extends Omit<Screen, 'path'> { pathname: string; search: string }

export const NOTHING: Screen = { path: '', title: '', details: [], selection: '', problems: [], recent: [] };

/** The screen to send. Off: nothing. On a page for keys or tokens: only its path and title. */
export function buildScreen(around: Around, on: boolean): Screen {
  if (!on) return NOTHING;
  const title = entry(around.title);
  if (isPrivatePage(around.pathname)) return { ...NOTHING, path: entry(around.pathname), title };
  return {
    path: entry(around.pathname + around.search),
    title,
    details: entries(around.details),
    selection: cut(around.selection.trim(), MAX_SELECTION),
    problems: entries(around.problems),
    recent: steps(around.recent),
  };
}
