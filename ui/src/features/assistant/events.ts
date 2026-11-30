// The conversation as the page follows it: each event from shaked turned into the next state. An
// item that didn't change keeps its identity, so only what changed is drawn again.
import { asRecord } from '@/lib/record';
import type { AssistantEvent, Item, SessionView, Switched, ToolItem, UiRequest, Usage, UserItem } from '@/model/assistant';

export interface Conversation {
  title: string;
  running: boolean;
  items: Item[];
  usage: Usage | null;
  /** What waits for a tab to do on its page. */
  ui: UiRequest[];
}

export const EMPTY: Conversation = { title: '', running: false, items: [], usage: null, ui: [] };

const KINDS = new Set<string>(['user', 'plan', 'thinking', 'text', 'tool', 'notice', 'end'] satisfies Item['kind'][]);

/** Whether `v` is an item this page can draw; a newer shaked may send others. */
const isItem = (v: unknown): v is Item => typeof asRecord(v).id === 'number' && KINDS.has(String(asRecord(v).kind));

/** The requests that are well formed; a call id may come as a number. */
export function uiRequests(v: unknown): UiRequest[] {
  if (!Array.isArray(v)) return [];
  return v.map(asRecord).flatMap(({ call, page }) =>
    ((typeof call === 'string' || typeof call === 'number') && typeof page === 'string' ? [{ call: String(call), page }] : []));
}

export const fromView = (v: Pick<SessionView, 'title' | 'running' | 'items' | 'usage' | 'ui'>): Conversation =>
  ({ title: v.title, running: v.running, items: v.items.filter(isItem), usage: v.usage, ui: uiRequests(v.ui) });

/** What each kind of event must hold. */
const SHAPES: Record<string, (e: Record<string, unknown>) => boolean> = {
  session: (e) => Array.isArray(e.items),
  item: (e) => isItem(e.item),
  delta: (e) => typeof e.id === 'number' && typeof e.text === 'string',
  state: (e) => typeof e.running === 'boolean',
  ui: (e) => Array.isArray(e.requests),
};

/** An event's data, or null when it isn't one. */
export function parseEvent(data: string): AssistantEvent | null {
  let e;
  try { e = asRecord(JSON.parse(data)); } catch { return null; }
  const type = String(e.type);
  if (!Object.hasOwn(SHAPES, type) || !SHAPES[type](e)) return null;
  return type === 'ui' ? { type: 'ui', requests: uiRequests(e.requests) } : (e as unknown as AssistantEvent);
}

/** The last item `is` holds for: what changes is nearly always at the end. */
function findLast(items: Item[], is: (i: Item) => boolean): number {
  let at = items.length - 1;
  while (at >= 0 && !is(items[at])) at--;
  return at;
}

const replaced = (items: Item[], at: number, item: Item) => [...items.slice(0, at), item, ...items.slice(at + 1)];

function withItem(items: Item[], item: Item): Item[] {
  const at = findLast(items, (i) => i.id === item.id);
  return at < 0 ? [...items, item] : replaced(items, at, item);
}

function withDelta(items: Item[], id: number, text: string): Item[] {
  const at = findLast(items, (i) => i.id === id);
  const item = items[at];
  return item?.kind === 'text' || item?.kind === 'thinking' ? replaced(items, at, { ...item, text: item.text + text }) : items;
}

/** The conversation after `e`. */
export function reduce(c: Conversation, e: AssistantEvent): Conversation {
  switch (e.type) {
    case 'session': return fromView(e);
    case 'item': return { ...c, items: withItem(c.items, e.item) };
    case 'delta': return { ...c, items: withDelta(c.items, e.id, e.text) };
    case 'state': return { ...c, running: e.running, title: e.title ?? c.title, usage: e.usage ?? c.usage };
    case 'ui': return { ...c, ui: e.requests };
  }
}

/** The call that waits for the person's decision, if one does. */
export const waitingIn = (c: Conversation): ToolItem | null =>
  (c.running ? c.items.find((i): i is ToolItem => i.kind === 'tool' && i.state === 'waiting') : null) ?? null;

/** The last thing the person asked. */
export function lastQuestion(c: Conversation): UserItem | null {
  const item = c.items[findLast(c.items, (i) => i.kind === 'user')];
  return item?.kind === 'user' ? item : null;
}

/** A notice's `switched`, when it is well formed. */
function switchOf(item: Item): Switched | null {
  if (item.kind !== 'notice') return null;
  const { tier, model } = asRecord(item.switched);
  return typeof tier === 'string' && typeof model === 'string' && tier && model ? { tier, model } : null;
}

/**
 * The models the answer planned by `planId` went on with, in order: to a stronger tier, or to
 * another provider. Only shaked's typed field counts; a notice saved before it switches nothing.
 */
export function switchesAfter(items: Item[], planId: number): Switched[] {
  const from = items.findIndex((i) => i.id === planId);
  const switches: Switched[] = [];
  for (let at = from + 1; from >= 0 && at < items.length; at++) {
    const item = items[at];
    if (item.kind === 'user' || item.kind === 'plan') break;
    const to = switchOf(item);
    if (to) switches.push(to);
  }
  return switches;
}

/** Whether a call that may have changed something (`changes`) ended between two states of one conversation. */
export function changedSomething(before: Conversation, after: Conversation, changes: (t: ToolItem) => boolean): boolean {
  if (before.items === after.items) return false;
  const was = new Map(before.items.map((i) => [i.id, i]));
  return after.items.some((i) => {
    if (i.kind !== 'tool' || i.state !== 'done' || was.get(i.id) === i || !changes(i)) return false;
    const old = was.get(i.id);
    return !(old?.kind === 'tool' && old.state === 'done');
  });
}
