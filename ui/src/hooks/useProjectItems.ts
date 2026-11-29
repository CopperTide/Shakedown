// A kind's items as the project lists them: one answer per page, read again after any change.
import { useEffect } from 'react';
import { listItems } from '@/api/project';
import type { ItemKind } from '@/model/project';
import { useQuery } from './useQuery';

/** Dispatched after project files change (a save, a delete, a world moved to a group), and after the assistant starts runs. */
export const PROJECT_CHANGED = 'shakedown:project-changed';

export const projectChanged = () => window.dispatchEvent(new Event(PROJECT_CHANGED));

/** Calls `reload` after each such change. */
export function useProjectChanged(reload: () => void) {
  useEffect(() => {
    window.addEventListener(PROJECT_CHANGED, reload);
    return () => window.removeEventListener(PROJECT_CHANGED, reload);
  }, [reload]);
}

/** The items of `kind`, shared by every reader on the page; a failed read keeps the last list. */
export function useProjectItems(kind: ItemKind) {
  const q = useQuery(`items:${kind}`, () => listItems(kind).then((r) => r.items), { shared: true, fresh: true, keepOnError: true });
  useProjectChanged(q.reload);
  return q;
}
