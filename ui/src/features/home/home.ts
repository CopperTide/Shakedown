// What Home shows about the week: experiments (and runs outside one) in the one status vocabulary,
// each counted by its runs' result runs, so a run a fork finished is Done, not Failed; and what
// needs attention, named and linked. Pure, so it is tested without a page.
import { type Said, combine, saidOf } from '@/lib/status';
import type { Branch, RunSummary } from '@/model/types';

const WEEK_MS = 7 * 86_400_000;

/** The run's result branch: the one shaked names, else its first. */
export const resultBranch = (r: RunSummary): Branch | undefined =>
  r.branches.find((b) => b.id === r.result_branch_id) ?? r.branches[0];

/** An experiment, or a run outside one: its name, where it opens, its status and when it last started. */
export interface Item {
  key: string;
  name: string;
  href: string;
  said: Said;
  at: string;
}

function hrefOf(r: RunSummary, b: Branch | undefined): string {
  const e = r.experiment;
  if (e?.file) return `/experiments/file/${e.file}`;
  if (e) return `/experiments/${e.id}`;
  return b ? `/runs/${r.id}/${b.id}` : '/experiments';
}

/** The group a run counts in: its experiment file, else its experiment, else the run itself. */
const groupOf = (r: RunSummary) => (r.experiment?.file ? `f:${r.experiment.file}` : r.experiment ? `e:${r.experiment.id}` : `r:${r.id}`);

/**
 * The runs grouped as the experiments list groups them (a file's deployments together, a run
 * outside an experiment on its own), newest first; each worded by its newest deployment's runs.
 */
export function itemsOf(runs: RunSummary[]): Item[] {
  const groups = new Map<string, RunSummary[]>();
  for (const r of [...runs].sort((a, b) => a.created_at.localeCompare(b.created_at))) {
    groups.set(groupOf(r), [...(groups.get(groupOf(r)) ?? []), r]);
  }
  return [...groups.entries()].map(([key, rs]) => {
    const last = rs[rs.length - 1];
    const newest = rs.filter((r) => (r.experiment?.id ?? r.id) === (last.experiment?.id ?? last.id));
    return {
      key,
      name: last.experiment?.name ?? last.name ?? last.task_id,
      href: hrefOf(last, resultBranch(last)),
      said: combine(newest.map((r) => resultBranch(r)).filter((b): b is Branch => !!b).map(saidOf)),
      at: last.created_at,
    };
  }).sort((a, b) => b.at.localeCompare(a.at));
}

export interface WeekStats {
  /** Experiments and runs outside one started in the last 7 days. */
  items: number;
  done: number;
  failed: number;
  running: number;
  /** Done over ended (done, stopped or failed); null when none ended. */
  doneRate: number | null;
}

/** This week's experiments by status. */
export function weekStats(runs: RunSummary[], now: number): WeekStats {
  const items = itemsOf(runs.filter((r) => now - Date.parse(r.created_at) <= WEEK_MS));
  const count = (...s: Said['status'][]) => items.filter((i) => s.includes(i.said.status)).length;
  const ended = count('done', 'stopped', 'failed');
  return { items: items.length, done: count('done'), failed: count('failed'), running: count('running', 'queued'), doneRate: ended ? count('done') / ended : null };
}

/** Experiments that failed or stopped, newest first, at most five. */
export function attention(runs: RunSummary[]): Item[] {
  return itemsOf(runs).filter((i) => i.said.status === 'failed' || i.said.status === 'stopped').slice(0, 5);
}

/** "Good morning", "Good afternoon" or "Good evening" for `hour`. */
export function greeting(hour: number): string {
  if (hour < 12) return 'Good morning';
  return hour < 18 ? 'Good afternoon' : 'Good evening';
}
