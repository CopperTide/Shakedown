// The assistant: its conversations, asking in one, following the answer, deciding on a call that
// waits, and stopping. shaked works on the answer itself, so a page that leaves changes nothing.
import type { AssistantStatus, Screen, SessionSummary, SessionView } from '@/model/assistant';
import { del, get, path, post } from './client';
import { api } from './core';

const at = (id: string, what = '') => path`/api/assistant/sessions/${id}` + what;

export const status = () => get<AssistantStatus>('/api/assistant');
export const listSessions = () => get<SessionSummary[]>('/api/assistant/sessions');
/** A new conversation, saved with its first question. */
export const createSession = () => post<SessionView>('/api/assistant/sessions', {});
export const getSession = (id: string) => get<SessionView>(at(id));
export const deleteSession = (id: string) => del<unknown>(at(id));
export const ask = (id: string, text: string, screen: Screen) => post<{ running: true }>(at(id, '/messages'), { text, screen });
export const stop = (id: string) => post<unknown>(at(id, '/stop'), {});

export const decide = (id: string, item: number, allow: boolean, note?: string) =>
  post<unknown>(at(id, '/decisions'), { item, allow, ...(note ? { note } : {}) });

/** The conversation's changes as they happen; the first event is always the whole conversation. */
export const follow = (id: string) => new EventSource(api(at(id, '/events')));
