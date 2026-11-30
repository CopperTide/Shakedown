// Dev only: answers /api/assistant with the conversations of assistantData.ts. A question gets a
// short streamed answer, a decision settles its call, and Stop ends the answer.
import type { AssistantEvent, EndItem, Item, SessionView } from '@/model/assistant';
import { NOTHING_USED, sessions, usage } from './assistantData';
import { serversAnswer } from './assistantServers';

const chats = new Map<string, SessionView>(sessions().map((s) => [s.id, s]));
const streams = new Set<FixtureStream>();
const updated = new Map<string, number>();

/** Stands in for `EventSource` on a conversation's events. */
class FixtureStream {
  onmessage: ((m: { data: string }) => void) | null = null;
  onerror: (() => void) | null = null;
  readyState = 1;

  constructor(readonly chat: SessionView) {
    streams.add(this);
    setTimeout(() => this.tell({ type: 'session', ...chat }), 50);
  }

  tell(e: AssistantEvent) { if (this.readyState === 1) this.onmessage?.({ data: JSON.stringify(e) }); }
  close() { this.readyState = 2; streams.delete(this); }
}

function tell(chat: SessionView, e: AssistantEvent) {
  updated.set(chat.id, Date.now());
  streams.forEach((s) => { if (s.chat === chat) s.tell(e); });
}

/** Adds an item, or replaces the one with its id. */
function put(chat: SessionView, item: Item) {
  chat.items = [...chat.items.filter((i) => i.id !== item.id), item].sort((a, b) => a.id - b.id);
  tell(chat, { type: 'item', item });
}

const nextId = (chat: SessionView) => (chat.items.at(-1)?.id ?? 0) + 1;

function finish(chat: SessionView, end: EndItem['end']) {
  chat.items.forEach((i) => { if (i.kind === 'tool' && (i.state === 'waiting' || i.state === 'running')) put(chat, { ...i, state: 'stopped' }); });
  put(chat, { id: nextId(chat), kind: 'end', end, usage: usage(), helpers: NOTHING_USED, seconds: 3.2 });
  chat.running = false;
  chat.usage = usage({ cost_usd: chat.usage.cost_usd + usage().cost_usd });
  tell(chat, { type: 'state', running: false, title: chat.title, usage: chat.usage });
}

const REPLY = 'This is the **fixture** answer. It comes in small pieces, as a real one does, so you can see the panel follow it.\n\n1. It starts with a thought.\n2. Then it writes.\n3. Then it ends, with its cost under it.\n\nGo to [Runs](/runs).';

/** Streams `text` into an item, a few characters at a time. */
async function grow(chat: SessionView, kind: 'thinking' | 'text', text: string) {
  const id = nextId(chat);
  put(chat, { id, kind, text: '' });
  for (let i = 0; i < text.length && chat.running; i += 3) {
    const piece = text.slice(i, i + 3);
    const item = chat.items.find((x) => x.id === id);
    if (item?.kind === kind) item.text += piece;
    tell(chat, { type: 'delta', id, text: piece });
    await new Promise((r) => setTimeout(r, 12));
  }
}

async function reply(chat: SessionView, text: string) {
  chat.title = chat.items.length ? chat.title : text.slice(0, 70);
  chat.running = true;
  tell(chat, { type: 'state', running: true, title: chat.title });
  put(chat, { id: nextId(chat), kind: 'user', text, seeing: null, at: new Date().toISOString() });
  await new Promise((r) => setTimeout(r, 700));
  await grow(chat, 'thinking', 'I only need to show how an answer looks while it comes in.');
  await grow(chat, 'text', REPLY);
  if (chat.running) finish(chat, 'done');
}

function decide(chat: SessionView, body: { item?: number; allow?: boolean }): [number, unknown] {
  const item = chat.items.find((i) => i.id === body.item);
  if (item?.kind !== 'tool' || item.state !== 'waiting') return [409, { error: 'This was already decided, or the answer was stopped.' }];
  put(chat, { ...item, state: body.allow ? 'done' : 'denied', result: body.allow ? { saved: true } : undefined });
  setTimeout(() => finish(chat, 'done'), 800);
  return [200, { decided: true }];
}

function newChat(): SessionView {
  const chat: SessionView = { id: `fixture-${Date.now()}`, title: 'New chat', running: false, items: [], usage: NOTHING_USED };
  chats.set(chat.id, chat);
  return chat;
}

function onSession(chat: SessionView, what: string, method: string, body: Record<string, unknown>): [number, unknown] | null {
  switch (`${method} ${what}`) {
    case 'GET ': return [200, chat];
    case 'DELETE ': chats.delete(chat.id); return [200, { deleted: chat.id }];
    case 'POST messages':
      if (chat.running) return [409, { error: 'Still working on your last question. Wait for it or stop it first.' }];
      void reply(chat, String(body.text));
      return [200, { running: true }];
    case 'POST decisions': return decide(chat, body);
    case 'POST stop': if (chat.running) finish(chat, 'stopped'); return [200, { stopped: true }];
    default: return null;
  }
}

const READY = { ready: true, models: { fast: 'claude-haiku-5-5', main: 'claude-sonnet-5-5', deep: 'claude-opus-5-5', router: 'claude-haiku-5-5' } };

/** A request to the assistant answered; null for any other request. */
export function assistantResponse(pathname: string, init?: RequestInit): Response | null {
  if (!/^\/api\/assistant(\/|$)/.test(pathname)) return null;
  const body = typeof init?.body === 'string' ? (JSON.parse(init.body) as Record<string, unknown>) : {};
  const [status, answer] = assistantAnswer(pathname, init?.method ?? 'GET', body) ?? [404, { error: `fixture API has no ${pathname}` }];
  return new Response(JSON.stringify(answer), { status, headers: { 'content-type': 'application/json' } });
}

const KIT = {
  folder: '/home/you/shop',
  skills: [
    { name: 'diagnose-run', description: 'Find out why a run failed, step by step, with evidence.', from: 'built in' },
    { name: 'improve-team', description: 'Make a team pass more often or cost less.', from: 'built in' },
    { name: 'walk-through', description: 'Lead a person through the app.', from: 'built in' },
    { name: 'check-refunds', description: 'Check that every refund matches its order.', from: 'project' },
  ],
  agents: [
    { name: 'trace-investigator', description: 'Follows one run step by step and reports what happened, with quotes.', from: 'built in', tier: 'fast', tools: ['runs_overview', 'runs_steps', 'read_run'] },
    { name: 'run-comparer', description: 'Finds where two runs went apart, and why.', from: 'built in', tier: 'fast', tools: ['runs_overview', 'runs_compare', 'runs_steps'] },
    { name: 'refund-auditor', description: 'Checks each refund in a run against its order.', from: 'project', tier: 'main', tools: ['runs_steps'] },
  ],
  problems: [{ path: 'assistant/skills/Refunds/SKILL.md', problem: 'a name is 1 to 40 lowercase letters, digits and dashes' }],
};

let memory = { folder: KIT.folder, text: 'Test a fix twice before saving it.', version: 1 };

/** The memory, kept as shaked keeps it: a save on an older version is refused. */
function remember(body: Record<string, unknown>): [number, unknown] {
  if (body.version !== memory.version) return [409, { error: 'The memory changed since it was read, so nothing was saved. Read it again and make the change on what it says now.' }];
  memory = { ...memory, text: String(body.text), version: memory.version + 1 };
  return [200, memory];
}

function assistantAnswer(pathname: string, method: string, body: Record<string, unknown>): [number, unknown] | null {
  if (pathname === '/api/assistant') return [200, READY];
  if (pathname === '/api/assistant/kit') return [200, KIT];
  if (pathname === '/api/assistant/memory') return method === 'PUT' ? remember(body) : [200, memory];
  if (pathname.startsWith('/api/assistant/servers')) return serversAnswer(pathname, method, body);
  if (pathname === '/api/assistant/sessions') {
    if (method === 'POST') return [200, newChat()];
    const listed = [...chats.values()].filter((c) => c.items.length);
    return [200, listed.map((c) => ({ id: c.id, title: c.title, updated_at: new Date(updated.get(c.id) ?? Date.now() - 3 * 3_600_000).toISOString() }))];
  }
  const m = /^\/api\/assistant\/sessions\/([^/]+)(?:\/([^/]+))?$/.exec(pathname);
  if (!m) return null;
  const chat = chats.get(decodeURIComponent(m[1]));
  return chat ? onSession(chat, m[2] ?? '', method, body) : [404, { error: 'there is no such conversation' }];
}

/** Makes `EventSource` answer for the conversations here, and leaves every other address to the real one. */
export function installAssistantStream() {
  const Real = window.EventSource;
  const make = (url: string | URL) => {
    const m = /\/api\/assistant\/sessions\/([^/]+)\/events$/.exec(String(url));
    const chat = m && chats.get(decodeURIComponent(m[1]));
    return chat ? new FixtureStream(chat) : new Real(url);
  };
  window.EventSource = Object.assign(function (url: string | URL) { return make(url); }, { CONNECTING: 0, OPEN: 1, CLOSED: 2 }) as unknown as typeof EventSource;
}
