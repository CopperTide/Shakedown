// Keeps this page's screen watch running, and the person's choice to share the screen or not.
import { useEffect, useLayoutEffect, useSyncExternalStore } from 'react';
import { useLocation } from 'react-router-dom';
import { useSonner } from 'sonner';
import type { Screen } from '@/model/assistant';
import { isActing } from '../hands/acting';
import { KEYS, recall, remember } from '../storage';
import { ScreenWatch } from './ScreenWatch';

let shared = recall(KEYS.screen) !== '0';
export const screenWatch = new ScreenWatch(shared);
const readers = new Set<() => void>();

export const isScreenShared = () => shared;

export function shareScreen(on: boolean): void {
  shared = on;
  remember(KEYS.screen, on ? null : '0');
  screenWatch.share(on);
  readers.forEach((r) => r());
}

function subscribe(reader: () => void) {
  readers.add(reader);
  return () => { readers.delete(reader); };
}

export const useScreenShared = () => useSyncExternalStore(subscribe, isScreenShared);

/** The text the person selected on the page, kept while they write. */
export const useSelectedText = () => useSyncExternalStore(screenWatch.subscribe, screenWatch.getSelection);

/** What a question sent now takes along. */
export const readScreen = (): Screen => screenWatch.read(shared);

/** Watches the page for as long as the app is open, also while the panel is closed. */
export function useScreenWatch(): void {
  const { pathname, search } = useLocation();
  const { toasts } = useSonner();
  // Before anything on the new page can be clicked or fail.
  useLayoutEffect(() => screenWatch.moved(pathname, search, isActing()), [pathname, search]);
  useEffect(() => screenWatch.start(), []);
  useEffect(() => toasts.forEach((t) => screenWatch.toasted(t)), [toasts]);
}
