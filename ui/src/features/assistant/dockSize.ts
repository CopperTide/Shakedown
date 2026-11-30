// The docked panel's width: the person's choice, kept, within what leaves the page usable.
import { useCallback, useEffect, useState, useSyncExternalStore } from 'react';
import { type Limits, clampWidth, readWidth, storeWidth } from '@/lib/split';
import { KEYS } from './storage';

/** From this width on, the panel is docked beside the page; below, it covers the page. */
const DOCKED_FROM = 1100;
export const WIDTHS: Limits = { min: 340, max: 720 };
const INITIAL = 400;
/** What the page keeps: the sidebar and a narrow column. */
const PAGE_MIN = 680;

const query = () => (typeof window.matchMedia === 'function' ? window.matchMedia(`(min-width: ${DOCKED_FROM}px)`) : null);

function subscribe(changed: () => void) {
  const q = query();
  q?.addEventListener('change', changed);
  return () => q?.removeEventListener('change', changed);
}

/** Whether the window is wide enough to dock the panel. */
export const isDocked = () => query()?.matches ?? true;

export const useDocked = () => useSyncExternalStore(subscribe, isDocked);

export const fitting = (width: number, windowWidth: number) => clampWidth(width, WIDTHS, windowWidth, PAGE_MIN);

/** The width drawn now and how to choose another; a smaller window narrows it without forgetting the choice. */
export function useDockWidth(): [number, (width: number) => void] {
  const [chosen, setChosen] = useState(() => readWidth(KEYS.width, INITIAL));
  const [room, setRoom] = useState(() => window.innerWidth);
  useEffect(() => {
    const onResize = () => setRoom(window.innerWidth);
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, []);
  const choose = useCallback((width: number) => {
    const next = fitting(width, window.innerWidth);
    setChosen(next);
    storeWidth(KEYS.width, next);
  }, []);
  return [fitting(chosen, room), choose];
}
