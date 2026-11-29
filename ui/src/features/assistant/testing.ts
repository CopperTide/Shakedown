// What the assistant's tests share: items, an event stream they drive by hand, and answers to its API.
import { vi } from 'vitest';
import type { AssistantEvent, Item, SessionView, ToolItem, Usage } from '@/model/assistant';

export const USAGE: Usage = {
  calls: 3, input_tokens: 100, cache_write_tokens: 70, cache_read_tokens: 830, output_tokens: 50,
  cost_usd: 0.04, uncached_cost_usd: 0.2, unpriced_calls: 0, seconds: 12, first_token_seconds: 0.8,
};
export const NO_USAGE: Usage = {
  calls: 0, input_tokens: 0, cache_write_tokens: 0, cache_read_tokens: 0, output_tokens: 0,
  cost_usd: 0, uncached_cost_usd: 0, unpriced_calls: 0, seconds: 0, first_token_seconds: null,
};

export const user = (id: number, text = 'Why did this fail?'): Item => ({ id, kind: 'user', text, seeing: null, at: '2026-11-28T10:00:00Z' });
export const text = (id: number, words = 'Because of step 17.'): Item => ({ id, kind: 'text', text: words });
export const tool = (id: number, name: string, input: unknown = {}, more: Partial<ToolItem> = {}): ToolItem =>
  ({ id, kind: 'tool', name, input, state: 'done', ...more });
export const view = (items: Item[], more: Partial<SessionView> = {}): SessionView =>
  ({ id: 's1', title: 'A chat', running: false, items, usage: USAGE, ...more });

/** An `EventSource` the test drives. */
export class FakeStream {
  static readonly CLOSED = 2;
  static all: FakeStream[] = [];
  onmessage: ((m: { data: string }) => void) | null = null;
  onerror: (() => void) | null = null;
  readyState = 1;
  constructor(readonly url: string) { FakeStream.all.push(this); }
  close() { this.readyState = 2; }
  send(e: AssistantEvent) { this.onmessage?.({ data: JSON.stringify(e) }); }
  session(v: SessionView) { this.send({ type: 'session', ...v }); }
  fail(closed: boolean) { this.readyState = closed ? 2 : 0; this.onerror?.(); }
  static get open() { return FakeStream.all.filter((s) => s.readyState !== 2); }
  static get last() { return FakeStream.all.at(-1)!; }
}

export interface Call { method: string; path: string; body: unknown }
type Answer = unknown | [status: number, body: unknown];

/** Answers requests by `METHOD /path`, a function's answer made anew each time; the calls made are in what it returns. */
export function mockApi(answers: Record<string, Answer | ((body: unknown) => Answer)>): Call[] {
  const calls: Call[] = [];
  FakeStream.all = [];
  vi.stubGlobal('EventSource', FakeStream);
  vi.stubGlobal('fetch', vi.fn(async (url: string, init?: RequestInit) => {
    const [method, path] = [init?.method ?? 'GET', String(url)];
    const body: unknown = init?.body ? JSON.parse(String(init.body)) : null;
    calls.push({ method, path, body });
    const found = answers[`${method} ${path}`];
    const answer = typeof found === 'function' ? await (found as (b: unknown) => Answer)(body) : found;
    if (answer instanceof Error) throw answer;
    const [status, says] = Array.isArray(answer) && typeof answer[0] === 'number' ? (answer as [number, unknown]) : [answer === undefined ? 404 : 200, answer ?? { error: 'not found' }];
    return new Response(JSON.stringify(says), { status });
  }));
  return calls;
}

export const READY = { ready: true, models: { fast: 'f', main: 'm', deep: 'd', router: null } };
