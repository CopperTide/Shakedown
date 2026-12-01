import { useEffect, useState } from 'react';
import { worldViewScreen, worldViews } from '@/api/worldViews';
import type { QueryState } from '@/hooks/query';
import { useQuery } from '@/hooks/useQuery';
import type { ScreenData } from './types';

/** The branch's world views; settled once it answered or failed (a failure means: draw the twin). */
export function useWorldViews(branchId: string) {
  const q = useQuery(branchId ? `world-views/${branchId}` : null, () => worldViews(branchId));
  return { defs: q.data, error: q.error, settled: q.data != null || q.error != null };
}

/** `value`, once it has held still for `ms` (at once when `ms` is 0). */
export function useDebounced<T>(value: T, ms: number): T {
  const [held, setHeld] = useState(value);
  useEffect(() => {
    if (ms <= 0) return;
    const id = window.setTimeout(() => setHeld(value), ms);
    return () => window.clearTimeout(id);
  }, [value, ms]);
  return ms <= 0 ? value : held;
}

export interface Stamped {
  data: ScreenData;
  /** `performance.now()` when it arrived: where interpolation of the world clock starts. */
  fetchedAt: number;
  /** The point it is of (`live`, `final`, a seq, or '' for core's default) and whether it is a quick read. */
  point: string;
  quick: boolean;
}

const MAX_CACHED = 160;
const recorded = new Map<string, Promise<Stamped>>();
/** The keys of `recorded` whose screen has arrived. */
const arrived = new Set<string>();

/** A recorded point's screen, from memory when it was read before (a recorded step never changes). */
function cachedScreen(key: string, load: () => Promise<Stamped>): Promise<Stamped> {
  const hit = recorded.get(key);
  if (hit) { recorded.delete(key); recorded.set(key, hit); return hit; }
  const p = load();
  recorded.set(key, p);
  p.then(() => { if (recorded.get(key) === p) arrived.add(key); }, () => recorded.delete(key));
  while (recorded.size > MAX_CACHED) {
    const old = recorded.keys().next().value as string;
    recorded.delete(old);
    arrived.delete(old);
  }
  return p;
}

/** The memory key of a recorded point's screen, exact or quick. */
const recordedKey = (branchId: string, view: string, screen: string, at: string, quick: boolean) =>
  `${branchId}|${view}|${screen}|${at}|${quick ? 'q' : 'x'}`;

/** Reads a recorded point's screen ahead into memory (once, quick), so playing on to it doesn't wait. */
export function prefetchScreen(branchId: string, view: string, screen: string, at: string): Promise<Stamped> {
  return loadScreen(branchId, view, screen, at, true, true);
}

/** Whether a recorded point's screen is in memory (quick or exact). */
export const hasScreen = (branchId: string, view: string, screen: string, at: string) =>
  arrived.has(recordedKey(branchId, view, screen, at, true)) || arrived.has(recordedKey(branchId, view, screen, at, false));

const LIVE_MS = 1000;
/** How long a recorded point holds still before its exact state is read (a scratch run of the world: seconds). */
const EXACT_AFTER_MS = 500;

const ONCE = { keepPrevious: true, keepOnError: true };
const POLL = { ...ONCE, poll: { ms: LIVE_MS, while: () => true } };

type Screen = { data: ScreenData | null; fetchedAt: number; error: string | null; pending: boolean };

/** A live screen, polled about once a second and again when new events come; idle unless `live`. */
function useLiveScreen(branchId: string, view: string, screen: string | null, live: boolean, events: number): Screen {
  const tick = useDebounced(live ? events : 0, 300);
  const key = live && screen ? `${branchId}|${view}|${screen}|live|${tick}` : null;
  const q = useQuery<Stamped>(key, () => loadScreen(branchId, view, screen ?? '', null, false, false), POLL);
  const shown = isFor(q.data, view, screen);
  return { data: shown?.data ?? null, fetchedAt: shown?.fetchedAt ?? 0, error: q.error, pending: false };
}

/**
 * A recorded screen: a quick read at once (each part's save as it is: milliseconds), then, once the point holds still
 * and nothing plays, the exact read (parts moved on to the step: seconds), swapped in when it lands; idle when `at` is null.
 */
function useRecordedScreen(branchId: string, view: string, screen: string | null, at: string | null, playing: boolean): Screen {
  const still = useDebounced(at, EXACT_AFTER_MS);
  const base = screen && at != null ? `${branchId}|${view}|${screen}|${at}` : null;
  const load = (quick: boolean) => () => loadScreen(branchId, view, screen ?? '', at, quick, true);
  const quickQ = useQuery<Stamped>(base && `${base}|q`, load(true), ONCE);
  const exactQ = useQuery<Stamped>(base && !playing && still === at ? `${base}|x` : null, load(false), ONCE);
  return pick(exactQ, quickQ, view, screen, at ?? '');
}

/** The exact screen for the point when it has landed, else the quick one for it, else the last quick one (kept while the next loads). */
function pick(exactQ: QueryState<Stamped>, quickQ: QueryState<Stamped>, view: string, screen: string | null, at: string): Screen {
  const exact = isFor(exactQ.data, view, screen, at);
  const shown = exact ?? isFor(quickQ.data, view, screen, at) ?? isFor(quickQ.data, view, screen);
  return { data: shown?.data ?? null, fetchedAt: shown?.fetchedAt ?? 0, error: exactQ.error ?? quickQ.error, pending: !exact || exactQ.loading };
}

/** One screen at a point: live, else recorded at `at` (quick while it moves or plays, exact once it holds still). */
export function useScreen(branchId: string, view: string, screen: string | null, at: string | null, live: boolean, events: number, playing = false): Screen {
  const liveScreen = useLiveScreen(branchId, view, screen, live, events);
  const recorded = useRecordedScreen(branchId, view, screen, live ? null : at, playing);
  return live ? liveScreen : recorded;
}

/** The answer, when it is for the screen asked for (and the point, when given): not the one before, kept while the next loads. */
const isFor = (s: Stamped | null, view: string, screen: string | null, point?: string) =>
  (s && s.data.view === view && s.data.screen === screen && (point == null || s.point === point) ? s : null);

/** A screen stamped with when it came; a recorded one from memory when read before. */
function loadScreen(branchId: string, view: string, screen: string, at: string | null, quick: boolean, recordedPoint: boolean): Promise<Stamped> {
  const point = at ?? '';
  const load = async (): Promise<Stamped> => ({ data: await worldViewScreen(branchId, view, screen, at, quick), fetchedAt: performance.now(), point, quick });
  return recordedPoint && at != null ? cachedScreen(recordedKey(branchId, view, screen, at, quick), load) : load();
}
