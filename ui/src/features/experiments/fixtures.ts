// Test data shaped as shaked answers it: experiments, their run rows and fork trees. Tests only.
import type { Experiment } from '@/model/experiment';
import type { ForkLine, RunRow, SetupReport } from '@/model/report';

/** One branch of a run's tree. */
export const fork = (branch_id: string, parent_id: string | null, status: string, extra: Partial<ForkLine> = {}): ForkLine => ({
  branch_id, parent_id, status: status as ForkLine['status'], error: null, created_at: `2026-11-29T0${branch_id.length}:00:00Z`,
  scored: status === 'passed' || status === 'failed', checks_passed: 0, checks_total: 0, cost_usd: null, world_end: null, ...extra,
});

/** A run row whose result is `forks`' `result` (default: its last). */
export function row(run: string | null, forks: ForkLine[], result = forks.at(-1)?.branch_id, extra: Partial<RunRow> = {}): RunRow {
  const r = forks.find((f) => f.branch_id === result);
  return {
    task_id: 't', repeat: 0, run_id: run, branch_id: forks[0]?.branch_id ?? null, result_branch_id: result ?? null, forks,
    status: r?.status ?? 'pending', error: null,
    outcome: r ? { status: r.status, error: r.error, checks: [], scored: r.scored, checks_passed: r.checks_passed, checks_total: r.checks_total,
      safety_violations: 0, denials: 0, flags: 0, measured_s: 1, estimated_s: null, tokens: 0, cost_usd: r.cost_usd, peak_context: null, world_end: r.world_end } : null,
    ...extra,
  };
}

/** A setup with `runs`. */
export const setup = (name: string, runs: RunRow[]) => ({ id: name, name, runs, finished_s: null, team: { id: 't', name: 'T', agents: [] } }) as unknown as SetupReport;

/** An experiment of `setups`. */
export const experiment = (id: string, setups: SetupReport[], extra: Partial<Experiment> = {}): Experiment => ({
  id, name: id, tasks: ['t'], benchmark: 'b', runs: 1, created_at: '2026-11-29T04:00:00Z', status: 'finished', legacy: false,
  ended_at: '2026-11-29T10:00:00Z', error: null, setups, ...extra,
});
