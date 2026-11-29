// The conversation's items as the rows it draws: finished calls that only read, and the thinking
// between them, fold into one row, so a long answer stays calm.
import type { Item, ThinkingItem, ToolItem } from '@/model/assistant';
import { readsAbout } from './toolTitles';

export type Folded = ToolItem | ThinkingItem;
export type Row = { key: number; item: Item } | { key: number; group: Folded[] };

const isFinishedRead = (i: Item): i is ToolItem => i.kind === 'tool' && (i.state === 'done' || i.state === 'failed') && readsAbout(i) !== null;

/** Two or more finished reads starting at `from`, with the thinking between them; else nothing. */
function groupAt(items: Item[], from: number): Folded[] {
  const group: Folded[] = [];
  let end = 0;
  for (let at = from; at < items.length; at++) {
    const item = items[at];
    if (isFinishedRead(item)) end = group.push(item);
    else if (item.kind === 'thinking' && group.length) group.push(item);
    else break;
  }
  const folded = group.slice(0, end);
  return folded.filter((i) => i.kind === 'tool').length > 1 ? folded : [];
}

export function rowsOf(items: Item[]): Row[] {
  const rows: Row[] = [];
  for (let at = 0; at < items.length;) {
    const group = isFinishedRead(items[at]) ? groupAt(items, at) : [];
    rows.push(group.length ? { key: items[at].id, group } : { key: items[at].id, item: items[at] });
    at += group.length || 1;
  }
  return rows;
}

/** Whether two rows draw the same: the same items, by identity. */
export function sameRow(a: Row, b: Row): boolean {
  if ('item' in a || 'item' in b) return 'item' in a && 'item' in b && a.item === b.item;
  return a.group.length === b.group.length && a.group.every((i, n) => i === b.group[n]);
}
