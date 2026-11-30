// The one way the UI talks to shaked: typed requests, on paths built with `path` and `qs` (lib/url).
import { errorMessage } from '@/lib/errors';
import { api } from './core';
import { remember, withCsrf } from './csrf';
import { tellFailure } from './failures';

export { path, qs } from '@/lib/url';

/** A request shaked refused: its status and shaked's `error` (else the body, else the status text). */
export class ApiError extends Error {
  /** The JSON shaked answered (e.g. `{problems}` or `{error, suggested}`), when it was JSON. */
  declare body?: unknown;
  constructor(public status: number, message: string, body?: unknown) {
    super(message);
    if (body !== undefined) Object.defineProperty(this, 'body', { value: body, enumerable: false });
  }
}

/** `path` (`/api/…`) on this page's core; the JSON answer, or null for an empty one. Failures are told to `onFailure`'s listeners. */
export async function request<T>(path: string, init?: RequestInit): Promise<T> {
  try {
    return await send<T>(path, init);
  } catch (e) {
    throw told(e, path, init);
  }
}

/** `request`, or null when there is nothing at `path` yet (404). That is not a failure. */
export async function getIfAny<T>(path: string): Promise<T | null> {
  try {
    return await send<T>(path);
  } catch (e) {
    if (e instanceof ApiError && e.status === 404) return null;
    throw told(e, path);
  }
}

function told(e: unknown, path: string, init?: RequestInit): unknown {
  tellFailure(path, init?.method, errorMessage(e));
  return e;
}

/**
 * The page's own requests in flight, and when the last one began or ended: a page has settled once
 * they are quiet. The assistant's are not the page's.
 */
export const traffic = { open: 0, last: 0 };

async function send<T>(path: string, init?: RequestInit): Promise<T> {
  if (path.startsWith('/api/assistant')) return receive<T>(path, init);
  traffic.open += 1;
  traffic.last = Date.now();
  try {
    return await receive<T>(path, init);
  } finally {
    traffic.open -= 1;
    traffic.last = Date.now();
  }
}

async function receive<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(api(path), withCsrf(init));
  remember(res);
  const text = await res.text();
  let body: unknown = null;
  try {
    body = text ? JSON.parse(text) : null;
  } catch {
    /* non-JSON body */
  }
  if (!res.ok) {
    const msg = (body as { error?: string } | null)?.error ?? (text || res.statusText);
    throw new ApiError(res.status, msg, body ?? undefined);
  }
  return body as T;
}

export const get = <T>(path: string) => request<T>(path);

/** POST with a JSON body, or a bare POST when there is none. */
export const post = <T>(path: string, body?: unknown) =>
  request<T>(path, body === undefined
    ? { method: 'POST' }
    : { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });

export const del = <T>(path: string) => request<T>(path, { method: 'DELETE' });
