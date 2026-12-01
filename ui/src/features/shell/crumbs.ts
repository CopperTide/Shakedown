// A page's place under its section, for the top bar's breadcrumb ("Experiments › Day 3 › Run 1 ›
// Fork"): the page names its trail with `useCrumbs`, the top bar reads it with `usePageCrumbs`.
import { useEffect, useSyncExternalStore } from 'react';

export interface Crumb {
  label: string;
  /** Where it goes; the last crumb (the page itself) has none. */
  to?: string;
}

let trail: Crumb[] = [];
const readers = new Set<() => void>();

function set(next: Crumb[]) {
  trail = next;
  readers.forEach((r) => r());
}

/** This page's trail under its section, cleared when the page goes. */
export function useCrumbs(crumbs: Crumb[]) {
  const key = JSON.stringify(crumbs);
  useEffect(() => {
    set(JSON.parse(key) as Crumb[]);
    return () => set([]);
  }, [key]);
}

/** The trail the page on screen named. */
export function usePageCrumbs(): Crumb[] {
  return useSyncExternalStore((r) => { readers.add(r); return () => readers.delete(r); }, () => trail, () => trail);
}
