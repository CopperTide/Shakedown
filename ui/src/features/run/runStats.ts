// The run header's figures: steps, reads and writes, abnormal actions, and the check.
import { actionsOf } from '@/model/actions';
import { runStartOf } from '@/model/events';
import { lastPayload } from '@/model/events';
import { isBookkeeping } from '@/features/world/twin';
import type { Event } from '@/model/types';

export interface RunStats {
  steps: number;
  reads: number;
  writes: number;
  /** Refused or failed actions. */
  abnormal: number;
  check: { passed: boolean; ok: number; total: number } | null;
  /** Safety checks the run violated, of those it was scored on. */
  safety: { violated: number; total: number } | null;
}

export function runStats(events: Event[], startSeq: number | null): RunStats {
  const own = events.filter((e) => e.kind !== 'run_start' && !isBookkeeping(e) && (startSeq == null || e.seq >= startSeq));
  const actions = actionsOf(events, startSeq).filter((a) => !a.inherited);
  const check = lastPayload(events, 'check');
  const list = Array.isArray(check?.checks) ? check.checks : [];
  const safety = list.filter((c) => c.safety);
  return {
    steps: own.length,
    reads: actions.filter((a) => a.effect === 'read').length,
    writes: actions.filter((a) => a.effect === 'write').length,
    abnormal: actions.filter((a) => a.outcome !== 'ok').length,
    check: check ? { passed: !!check.passed, ok: list.filter((c) => c.passed).length, total: list.length } : null,
    safety: safety.length ? { violated: safety.filter((c) => !c.passed).length, total: safety.length } : null,
  };
}

/** "16/19": checks passed of all (the run's status word says whether it reached the end); Passed or Failed without named checks. */
export const checksText = (c: NonNullable<RunStats['check']>): string => (c.total ? `${c.ok}/${c.total}` : c.passed ? 'Passed' : 'Failed');

/** "◆ 1 of 4 violated", "0 of 4 violated". */
export function safetyLine(s: NonNullable<RunStats['safety']>): string {
  return `${s.violated ? '◆ ' : ''}${s.violated} of ${s.total} violated`;
}

/** The task a branch's run is of, from its `run_start`. */
export const taskOf = (events: Event[]) => runStartOf(events)?.task_id ?? '';
