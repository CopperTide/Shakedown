// The assistant: its conversations, asking in one, following the answer, deciding on a call that
// waits, and stopping. shaked works on the answer itself, so a page that leaves changes nothing.
import type { AssistantStatus, Screen, SessionSummary, SessionView, UiResult, UiTake } from '@/model/assistant';
import { del, get, path, post, request } from './client';
import { api } from './core';

const at = (id: string, what = '') => path`/api/assistant/sessions/${id}` + what;

export const status = () => get<AssistantStatus>('/api/assistant');
export const listSessions = () => get<SessionSummary[]>('/api/assistant/sessions');
/** A new conversation, saved with its first question. */
export const createSession = () => post<SessionView>('/api/assistant/sessions', {});
export const getSession = (id: string) => get<SessionView>(at(id));
export const deleteSession = (id: string) => del<unknown>(at(id));
/** `page`: this tab's id, so that only it does what the answer asks of a page. `shared`: whether it shares its screen. */
export const ask = (id: string, text: string, screen: Screen, page: string, shared: boolean) =>
  post<{ running: true }>(at(id, '/messages'), { text, screen, page, shared });
export const stop = (id: string) => post<unknown>(at(id, '/stop'), {});

export const decide = (id: string, item: number, allow: boolean, note?: string) =>
  post<unknown>(at(id, '/decisions'), { item, allow, ...(note ? { note } : {}) });

/** Takes what the answer asks of this tab: given once, and 409 ever after. */
export const takeUi = (id: string, call: string, page: string) => post<UiTake>(at(id, path`/ui/${call}/take`), { page });

/** A body this small still goes when the page unloads: browsers keep at most 64 KB in flight. */
const KEEPALIVE_MAX = 60_000;

/** What came of it. It may be sent again: shaked keeps the first. */
export function sendUiResult(id: string, call: string, page: string, result: UiResult) {
  const body = JSON.stringify({ page, result });
  return request<unknown>(at(id, path`/ui/${call}`), {
    method: 'POST', headers: { 'content-type': 'application/json' }, body, keepalive: body.length <= KEEPALIVE_MAX,
  });
}

/** The conversation's changes as they happen; the first event is always the whole conversation. */
export const follow = (id: string) => new EventSource(api(at(id, '/events')));
