// Who hears about requests that failed: the assistant can then say what went wrong on the page. A
// listener gets the method, the path without its query, and the error; never a body or a header.

export interface Failure { method: string; path: string; message: string }

type Listener = (f: Failure) => void;
const listeners = new Set<Listener>();

/** Calls `listener` for every request that fails; returns how to stop. */
export function onFailure(listener: Listener): () => void {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

export function tellFailure(path: string, method: string | undefined, message: string): void {
  const failure = { method: (method ?? 'GET').toUpperCase(), path: path.split('?')[0], message };
  listeners.forEach((l) => l(failure));
}
