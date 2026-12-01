// The one status vocabulary every page uses for a run, a fork, an experiment and Home:
// ○ Queued, ● Running, ✓ Done, ■ Stopped, ✗ Failed. Only Failed is coloured (ISA-101).
// A run is Done once its world reached the end and was scored there, whatever its checks say;
// how many checks passed is a number beside the word, not a different word. Pure.
import { type Mark, mark } from './mark';

export type Status = 'queued' | 'running' | 'done' | 'stopped' | 'failed';

export const STATUS_MARK: Record<Status, Mark> = {
  queued: mark('○', 'Queued'),
  running: mark('●', 'Running'),
  done: mark('✓', 'Done'),
  stopped: mark('■', 'Stopped'),
  failed: mark('✗', 'Failed', true),
};

/** The statuses in the order a list puts them: what still goes on first. */
export const STATUSES: Status[] = ['running', 'queued', 'done', 'stopped', 'failed'];

/** A status with why, when it needs one: a failure's short reason and full error, a stop's cause. */
export interface Said {
  status: Status;
  /** At most four words on screen: "Lost connection", "Spend cap", "By you". */
  reason?: string;
  /** The full error, for the hint. */
  error?: string | null;
}

export const goesOn = (s: Status) => s === 'queued' || s === 'running';

/** Short reasons, first match wins; the full error stays in the hint. */
const REASONS: [RegExp, string][] = [
  [/spend|budget|limit of usd/i, 'Spend cap'],
  [/timed? ?out|timeout/i, 'Timed out'],
  [/tool ?error/i, 'Tool error'],
  [/error sending|connection|connect|upstream|unreachable|network|50[234]/i, 'Lost connection'],
  [/rate.?limit|429/i, 'Rate limited'],
  [/model|provider|api key/i, 'Model error'],
  [/says it failed|gave up/i, 'Agent gave up'],
  [/could not start|no such|not installed/i, "Couldn't start"],
];

/** A failure in at most four words, from its error. */
export function reasonOf(error: string | null | undefined): string {
  if (!error) return 'Error';
  return REASONS.find(([re]) => re.test(error))?.[1] ?? 'Error';
}

/**
 * What a branch (or an experiment's run row) says, from shaked's status and error. A run that
 * failed its checks with no error reached the end: Done. `pending` is a run not started yet,
 * `starting` one being set up, `error` one that could not start, `missing` one deleted.
 */
export function saidOf({ status, error }: { status: string; error?: string | null }): Said {
  switch (status) {
    case 'passed': return { status: 'done' };
    case 'failed': return error ? { status: 'failed', reason: reasonOf(error), error } : { status: 'done' };
    case 'running': case 'starting': return { status: 'running' };
    case 'queued': case 'pending': return { status: 'queued' };
    case 'budget_exceeded': return { status: 'stopped', reason: 'Spend cap', error };
    case 'stopped': return { status: 'stopped', reason: 'By you' };
    case 'interrupted': return { status: 'failed', reason: 'Interrupted', error };
    case 'missing': return { status: 'failed', reason: 'Deleted' };
    default: return { status: 'failed', reason: reasonOf(error), error };
  }
}

/**
 * Several runs as one (an experiment's): Running while any goes on, else Done when any reached
 * the end, else Stopped when any stopped, else Failed with the newest failure's reason. Queued
 * only when every run waits. `said` lists the runs oldest first.
 */
export function combine(said: Said[]): Said {
  if (!said.length) return { status: 'queued' };
  if (said.some((s) => s.status === 'running')) return { status: 'running' };
  if (said.every((s) => s.status === 'queued')) return { status: 'queued' };
  if (said.some((s) => s.status === 'queued')) return { status: 'running' };
  if (said.some((s) => s.status === 'done')) return { status: 'done' };
  const last = (st: Status) => said.filter((s) => s.status === st).at(-1);
  return last('stopped') ?? last('failed') ?? said[said.length - 1];
}
