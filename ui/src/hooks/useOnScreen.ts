// What a page shows that its address doesn't say: the open tab, a filter, unsaved changes. Each
// component reports its own, and the assistant gets them with a question.
import { useEffect, useId } from 'react';

const shown = new Map<string, string>();
const readers = new Set<() => void>();
let lines: string[] = [];

/** Reports (or, with null, withdraws) a line. A changed line moves to the end: newest last. */
export function reportOnScreen(id: string, line: string | null): void {
  if ((shown.get(id) ?? null) === line) return;
  shown.delete(id);
  if (line !== null) shown.set(id, line);
  lines = [...shown.values()];
  readers.forEach((r) => r());
}

/** What the page reports, as `name: value` lines, newest last. */
export const onScreen = (): string[] => lines;

export function subscribeOnScreen(reader: () => void): () => void {
  readers.add(reader);
  return () => { readers.delete(reader); };
}

/**
 * Tells the assistant that the page shows `name: value` ("Tab: Event log"), until the component
 * unmounts or the value is empty. Only for what is chosen or open, never for a secret.
 */
export function useOnScreen(name: string, value: string | number | boolean | null | undefined): void {
  const id = useId();
  const line = value == null || value === '' || value === false ? null : `${name}: ${value === true ? 'yes' : value}`;
  useEffect(() => { reportOnScreen(id, line); }, [id, line]);
  useEffect(() => () => reportOnScreen(id, null), [id]);
}

/** The line of work the person could lose: the assistant asks and warns before it acts on such a page. */
export const UNSAVED = 'Unsaved changes';

/** Tells the assistant that a form or dialog holds a draft that leaving or closing it would lose. */
export const useUnsaved = (dirty: boolean) => useOnScreen(UNSAVED, dirty);
