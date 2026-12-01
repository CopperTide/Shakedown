import type { BranchView, Recording } from '@/model/twin';
import type {
  BranchDetail, Change, Event, ForkResponse, RestoreMode, RestorePlan, RowsResponse, StatusEvent, Team,
} from '@/model/types';
import { get, path, post, qs } from './client';
import { api } from './core';
import { tracked } from '@/lib/productAnalytics';

/** A branch with its events; `lean` leaves model bodies out; fetch a selected call with `branchEvent`. */
export const branch = (id: string, lean = false) => get<BranchDetail>(path`/api/branches/${id}` + (lean ? qs({ lean: 1 }) : ''));

/** A selected step's full payload; the run page initially loads lean events. */
export const branchEvent = (id: string, seq: number) => get<Event>(path`/api/branches/${id}/events/${seq}`);

export const rows = (id: string, seq: number, keys: string[]) =>
  get<RowsResponse>(path`/api/branches/${id}/rows` + qs({ seq, keys: keys.join(',') }));

/** What a fork asks for: where, the agent `changes` or another `team` (a run an external system drives only), the
 * restore, and its own spend cap (absent: the parent's). */
export interface ForkAsk {
  at_seq: number;
  changes?: Record<string, Change>;
  restore?: RestoreMode;
  team?: Team;
  max_cost_usd?: number;
}

/** The fork request's body: `team` in place of `changes`, the cap only when one is asked for. */
export function forkBody({ at_seq, changes = {}, restore = 'exact', team, max_cost_usd }: ForkAsk) {
  const body = team ? { at_seq, restore, team } : { at_seq, changes, restore };
  return max_cost_usd == null ? body : { ...body, max_cost_usd };
}

export const fork = (id: string, ask: ForkAsk) =>
  post<ForkResponse>(path`/api/branches/${id}/fork`, forkBody(ask)).then(tracked('fork made'));

/** How each part of a fork at `at_seq` would be restored; a 409 names the part that can't be. */
export const restorePlan = (id: string, at_seq: number, restore: RestoreMode) =>
  get<RestorePlan>(path`/api/branches/${id}/restore-plan` + qs({ at_seq, restore }));

/** Pause or resume a live branch: its calls wait while paused (`{paused, changed}`). */
export const setPaused = (id: string, paused: boolean) =>
  post<{ paused: boolean; changed: boolean }>(path`/api/branches/${id}/${paused ? 'pause' : 'resume'}`, {});

/** Stop a live branch: it ends `stopped`, unscored; the stream's status says when. */
export const stopBranch = (id: string) => post<{ stopping: boolean }>(path`/api/branches/${id}/stop`, {});

/** The branch's digital twin after each step that wrote anything, inherited views included. */
export const views = (id: string) => get<BranchView[]>(path`/api/branches/${id}/views`);

/** Whether the branch (or the parent it inherits from) has a plant recording. */
export const recording = (id: string) => get<Recording>(path`/api/branches/${id}/recording`);

/** Subscribe to a branch's SSE feed. Returns a function that closes it. */
export function stream(
  id: string,
  onEvent: (e: Event) => void,
  onStatus: (s: StatusEvent) => void,
  options: { after?: number; lean?: boolean } = {},
): () => void {
  const suffix = options.after == null && !options.lean ? '' : qs({ ...(options.after == null ? {} : { after: options.after }), ...(options.lean ? { lean: 1 } : {}) });
  const es = new EventSource(api(path`/api/branches/${id}/stream` + suffix));
  const listen = <T>(name: string, fn: (v: T) => void) =>
    es.addEventListener(name, (m) => {
      try {
        fn(JSON.parse((m as MessageEvent).data) as T);
      } catch {
        /* malformed frame: skip */
      }
    });
  listen<Event>('event', onEvent);
  listen<StatusEvent>('status', onStatus);
  return () => es.close();
}
