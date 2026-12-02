// An experiment in the one status vocabulary (`lib/status.ts`): its status from its runs' result
// runs, the few numbers its summary line shows, its fork trees, and the run Watch and Timeline
// open. shaked picks each run's result run (`result_branch_id`); this only words it. Pure.
import { branchTree } from '@/features/runs/tree';
import { fmt, span, when } from '@/lib/format';
import { type Said, combine, goesOn, reasonOf, saidOf } from '@/lib/status';
import type { Experiment } from '@/model/experiment';
import type { ForkLine, RunOutcome, RunRow } from '@/model/report';
import type { BranchStatus } from '@/model/types';

/** A run row's result branch: its first branch, or the fork that finished it. */
export const resultOf = (r: RunRow) => r.result_branch_id ?? r.branch_id;

/** What a run row says, from its result run. */
export const rowSaid = (r: RunRow): Said => saidOf({ status: r.status, error: r.outcome?.error ?? r.error });

/**
 * A run's checks passed of all it was scored on, safety ones included, as its run page counts them.
 * shaked's own `checks_passed`/`checks_total` leave the safety checks out; they stand in only when
 * the outcome lists no checks.
 */
export function checkCount(o: Pick<RunOutcome, 'checks' | 'checks_passed' | 'checks_total'>): { passed: number; total: number } {
  const list = o.checks ?? [];
  return list.length ? { passed: list.filter((c) => c.passed).length, total: list.length } : { passed: o.checks_passed, total: o.checks_total };
}

const countLine = (o: RunOutcome) => {
  const { passed, total } = checkCount(o);
  return { checks_passed: passed, checks_total: total };
};

/** What a row's outcome says of its branch, for a shaked that lists no forks. */
function outcomeLine(o: RunRow['outcome']): Pick<ForkLine, 'scored' | 'checks_passed' | 'checks_total' | 'cost_usd' | 'world_end'> {
  if (!o) return { scored: false, checks_passed: 0, checks_total: 0, cost_usd: null, world_end: null };
  return { scored: o.scored, ...countLine(o), cost_usd: o.cost_usd, world_end: o.world_end ?? null };
}

/** A row's fork tree, its result counted from the row's outcome; a shaked that lists no forks gives the row as its only branch. */
export function forksOf(r: RunRow): ForkLine[] {
  const o = r.outcome;
  if (r.forks?.length) return o ? r.forks.map((f) => (f.branch_id === resultOf(r) ? { ...f, ...countLine(o) } : f)) : r.forks;
  if (!r.branch_id) return [];
  const status = (r.outcome?.status ?? r.status) as BranchStatus;
  return [{ branch_id: r.branch_id, parent_id: null, status, error: r.outcome?.error ?? r.error, created_at: '', ...outcomeLine(r.outcome) }];
}

/** One line of a run's tree: the branch, how deep it sits, and whether it is the result. */
export interface TreeLine { fork: ForkLine; depth: number; result: boolean }

/** A row's branches in tree order, the result run marked. */
export function treeOf(r: RunRow): TreeLine[] {
  const result = resultOf(r);
  const nodes = forksOf(r).map((f) => ({ ...f, id: f.branch_id }));
  return branchTree(nodes).map(({ branch, depth }) => ({ fork: branch, depth, result: branch.branch_id === result }));
}

export const rowsOf = (e: Experiment): RunRow[] => e.setups.flatMap((s) => s.runs);

/**
 * The experiment's status from its rows: a run that never started counts only while the
 * experiment still runs; one someone stopped before anything finished is Stopped by you.
 */
export function experimentSaid(e: Pick<Experiment, 'status' | 'error'>, rows: RunRow[]): Said {
  const live = e.status === 'running';
  const said = rows.map(rowSaid).filter((s) => live || s.status !== 'queued');
  const stopped: Said = { status: 'stopped', reason: 'By you' };
  if (!said.length) {
    if (live || !e.error) return { status: 'queued' };
    return e.error === 'stopped' ? stopped : { status: 'failed', reason: reasonOf(e.error), error: e.error };
  }
  const s = combine(said);
  return e.error === 'stopped' && s.status !== 'done' && !goesOn(s.status) ? stopped : s;
}

export interface Summary {
  said: Said;
  /** Checks passed over the runs that reached the end (else over those scored as they stood, at a cap); null when none. */
  checks: { passed: number; total: number } | null;
  safety: number;
  /** What every run and fork spent; null when none says. */
  spend: number | null;
  cap: number | null;
  /** From the start to the last run's end. */
  seconds: number | null;
  /** The world time of the run that says the status (running, or stopped at the cap). */
  worldTime: string | null;
  createdAt: string;
  /** The run Watch and Timeline open: the newest that reached the end, else the newest started. */
  result: { runId: string; branchId: string } | null;
}

const sum = (xs: (number | null | undefined)[]) => (xs.some((x) => x != null) ? xs.reduce<number>((a, x) => a + (x ?? 0), 0) : null);

function placeOf(r: RunRow | undefined) {
  const branchId = r && resultOf(r);
  return r?.run_id && branchId ? { runId: r.run_id, branchId } : null;
}

/** Checks passed and total over `rows`; null without any. */
function checksOver(rows: RunRow[]): Summary['checks'] {
  if (!rows.length) return null;
  const counts = rows.flatMap((r) => (r.outcome ? [checkCount(r.outcome)] : []));
  return { passed: sum(counts.map((c) => c.passed)) ?? 0, total: sum(counts.map((c) => c.total)) ?? 0 };
}

function secondsOf(e: Experiment): number | null {
  const finished = e.setups.map((s) => s.finished_s).filter((x): x is number => x != null);
  if (finished.length) return Math.max(...finished);
  return e.ended_at ? (Date.parse(e.ended_at) - Date.parse(e.created_at)) / 1000 : null;
}

/** The experiment's summary from its detail. */
export function summaryOf(e: Experiment): Summary {
  const rows = rowsOf(e);
  const said = experimentSaid(e, rows);
  const done = rows.filter((r) => rowSaid(r).status === 'done');
  const telling = rows.filter((r) => rowSaid(r).status === said.status);
  return {
    said,
    checks: checksOver(done.length ? done : rows.filter((r) => r.outcome?.scored)),
    safety: rows.reduce((n, r) => n + (r.outcome?.scored ? r.outcome.safety_violations : 0), 0),
    spend: sum(rows.flatMap(forksOf).map((f) => f.cost_usd)),
    cap: e.max_cost_usd ?? null,
    seconds: secondsOf(e),
    worldTime: telling.at(-1)?.outcome?.world_end ?? null,
    createdAt: e.created_at,
    result: placeOf(done.at(-1)) ?? placeOf(rows.filter((r) => r.run_id).at(-1)),
  };
}

/** One figure of a summary line, its label on hover. */
export interface Piece { text: string; hint: string }

const money = (x: number | null) => fmt(x ?? 0, 'usd');
const piece = (text: string | null, hint: string): Piece[] => (text ? [{ text, hint }] : []);

/** "14/17" in a list; "14 of 17 checks" on a page. */
const checksOf = (sm: Summary, place: 'list' | 'page') =>
  piece(sm.checks && (place === 'page' ? `${sm.checks.passed} of ${sm.checks.total} checks` : `${sm.checks.passed}/${sm.checks.total}`), 'Checks passed');
const spendOf = (sm: Summary) => piece(sm.spend != null ? money(sm.spend) : null, 'Spent, every run and fork');
const spendOfCap = (sm: Summary) => piece(sm.cap != null ? `${money(sm.spend)} / ${money(sm.cap)}` : sm.spend != null ? money(sm.spend) : null, 'Spent / spend cap per run');

/** When it stopped, in world time (the reason is beside the status word). */
const stoppedAt = ({ worldTime }: Summary) => piece(worldTime, 'World time when it stopped');

/** The list's tail (when it ran) or the page's (safety, spend, start to finish). */
function tailOf(sm: Summary, place: 'list' | 'page', now: Date): Piece[] {
  if (place === 'list') return piece(when(sm.createdAt, now), new Date(sm.createdAt).toLocaleString());
  return [...piece(`${sm.safety} safety`, 'Safety violations'), ...spendOf(sm), ...piece(sm.seconds != null ? span(sm.seconds) : null, 'Start to finish')];
}

/**
 * The numbers beside the status word, as few as say it: Running: world time, spend of cap; Done:
 * checks, spend (the page adds safety and time, the list when it ran); Stopped: world time, checks, spend;
 * Failed: the reason (the full error is its hint).
 */
export function piecesOf(sm: Summary, place: 'list' | 'page', now = new Date()): Piece[] {
  const { said } = sm;
  switch (said.status) {
    case 'running': return [...piece(sm.worldTime, 'World time'), ...spendOfCap(sm)];
    case 'queued': return [];
    case 'done': return [...checksOf(sm, place), ...(place === 'list' ? spendOf(sm) : []), ...tailOf(sm, place, now)];
    case 'stopped': return [...stoppedAt(sm), ...checksOf(sm, place), ...spendOf(sm)];
    case 'failed': return piece(said.reason ?? 'Error', said.error ?? 'Failed');
  }
}
