// The experiment a run belongs to (shaked names it on the run: `GET /api/runs/{id}`), and the run's
// place among the experiment's runs: for the switcher's hops and the breadcrumb.
import { experiment } from '@/api/experiments';
import { run } from '@/api/runs';
import { type Column, columnOf } from '@/features/experiments/model';
import type { Experiment } from '@/model/experiment';
import type { RunSummary } from '@/model/types';

/** The run and the experiment it is one of (null outside one). */
export interface RunPlace { run: RunSummary; experiment: Experiment | null }

/** The run with its experiment read in full. */
export async function placeOfRun(runId: string): Promise<RunPlace> {
  const r = await run(runId);
  return { run: r, experiment: r.experiment ? await experiment(r.experiment.id).catch(() => null) : null };
}

/** The query key every reader of a run's place shares. */
export const placeKey = (runId: string) => `run-place:${runId}`;

/**
 * The experiment's setups as strips, and its started runs in order (each with its setup and its
 * place there: run `n` of `of`) with where `runId` sits among them.
 */
export function switchOf(e: Experiment, runId: string) {
  const columns: Column[] = e.setups.map(columnOf);
  const started = columns.flatMap((c) => c.runs.flatMap((r, i) => (r.href ? [{ ...r, setup: c.name, n: i + 1, of: c.runs.length }] : [])));
  return { columns, started, at: started.findIndex((r) => r.runId === runId) };
}

/** "Run 2": the run's place among its setup's runs, or null when the experiment doesn't list it. */
export function runNumber(e: Experiment, runId: string): number | null {
  for (const s of e.setups) {
    const i = s.runs.findIndex((r) => r.run_id === runId);
    if (i >= 0) return i + 1;
  }
  return null;
}
