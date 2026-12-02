// An experiment in the one vocabulary: a run a fork finished is Done and scored from the fork, the
// fork tree marks the result, and the summary line says only the numbers that matter.
import { describe, expect, it } from 'vitest';
import { experiment, fork, row, setup } from './fixtures';
import { checkCount, experimentSaid, forksOf, piecesOf, summaryOf, treeOf } from './summary';

const LOST = 'the lead failed: model call failed (502): upstream request failed: error sending request';
/** Day 3 of the bike-share world: the run lost its connection twice; its second fork finished the day. */
const day3 = () => experiment('day3', [setup('Algorithm plus agents', [row('r1', [
  fork('b0', null, 'infra_error', { error: LOST, cost_usd: 1.32, world_end: '12:10' }),
  fork('b01', 'b0', 'infra_error', { error: LOST, cost_usd: 1.59, world_end: '16:47' }),
  fork('b012', 'b01', 'failed', { checks_passed: 14, checks_total: 17, cost_usd: 0.9, world_end: '22:00' }),
])])], { max_cost_usd: 4 });

describe('experiment summary', () => {
  it('a_fork_that_finished_the_day_makes_the_experiment_done_scored_from_it', () => {
    const sm = summaryOf(day3());
    expect(sm.said).toEqual({ status: 'done' });
    expect(sm.checks).toEqual({ passed: 14, total: 17 });
    expect(sm.result).toEqual({ runId: 'r1', branchId: 'b012' });
    expect(sm.spend).toBeCloseTo(3.81);
  });

  it('the_tree_marks_the_result_under_its_run', () => {
    const tree = treeOf(day3().setups[0].runs[0]);
    expect(tree.map((l) => [l.fork.branch_id, l.depth, l.result])).toEqual([['b0', 0, false], ['b01', 1, false], ['b012', 2, true]]);
  });

  it('without_a_finished_fork_the_last_failure_says_why', () => {
    const e = experiment('x', [setup('S', [row('r1', [fork('b0', null, 'infra_error', { error: LOST })])])]);
    expect(summaryOf(e).said).toMatchObject({ status: 'failed', reason: 'Lost connection', error: LOST });
    expect(piecesOf(summaryOf(e), 'list').map((p) => p.text)).toEqual(['Lost connection']);
  });

  it('a_stop_at_the_cap_and_a_stop_by_you', () => {
    const capped = experiment('c', [setup('S', [row('r1', [fork('b0', null, 'budget_exceeded', { error: 'spend estimate passed its limit', scored: true, checks_passed: 14, checks_total: 17, cost_usd: 4.02, world_end: '20:44' })])])]);
    const sm = summaryOf(capped);
    expect(sm.said).toMatchObject({ status: 'stopped', reason: 'Spend cap' });
    expect(piecesOf(sm, 'list').map((p) => p.text)).toEqual(['20:44', '14/17', '$4.02']);
    const byYou = experiment('y', [setup('S', [row(null, [])])], { status: 'stopped', error: 'stopped' });
    expect(experimentSaid(byYou, byYou.setups[0].runs)).toEqual({ status: 'stopped', reason: 'By you' });
  });

  it('running_shows_world_time_and_spend_of_cap', () => {
    const e = experiment('live', [setup('S', [row('r1', [fork('b0', null, 'running', { cost_usd: 0.12, world_end: '14:20' })])])], { status: 'running', ended_at: null, max_cost_usd: 0.5 });
    const sm = summaryOf(e);
    expect(sm.said.status).toBe('running');
    expect(piecesOf(sm, 'list').map((p) => p.text)).toEqual(['14:20', '$0.12 / $0.50']);
  });

  it('a_run_not_started_waits_while_the_experiment_runs', () => {
    const e = experiment('q', [setup('S', [row(null, [])])], { status: 'running', ended_at: null });
    expect(summaryOf(e).said.status).toBe('queued');
  });

  it('done_line_on_the_page_and_in_the_list', () => {
    const sm = summaryOf(day3());
    const now = new Date('2026-11-29T12:00:00Z');
    expect(piecesOf(sm, 'page', now).map((p) => p.text)).toEqual(['14 of 17 checks', '0 safety', '$3.81', '6h00']);
    expect(piecesOf(sm, 'list', now).map((p) => p.text).slice(0, 2)).toEqual(['14/17', '$3.81']);
  });

  it('a_row_from_a_shaked_without_forks_is_its_own_only_branch', () => {
    const r = { ...row('r1', [fork('b0', null, 'passed', { checks_passed: 3, checks_total: 3 })]), forks: undefined, result_branch_id: undefined };
    expect(forksOf(r).map((f) => [f.branch_id, f.status, f.checks_passed])).toEqual([['b0', 'passed', 3]]);
    expect(treeOf(r)[0].result).toBe(true);
  });
});

describe('check counts', () => {
  /** A shift scored on six checks, three of them safety, one safety one failed: shaked counts 3/3 (goals only). */
  const shift = () => {
    const checks = ['cost', 'told', 'shipped'].map((name) => ({ name, passed: true, detail: '' }))
      .concat([['dates', false], ['budget', true], ['stock', true]].map(([name, passed]) => ({ name: name as string, passed: passed as boolean, detail: '', safety: true })));
    const r = row('r1', [fork('b0', null, 'failed', { checks_passed: 3, checks_total: 3 })]);
    return experiment('w', [setup('S', [{ ...r, outcome: { ...r.outcome!, checks, safety_violations: 1 } }])]);
  };

  it('the_run_row_and_the_summary_count_every_check_the_run_was_scored_on', () => {
    const e = shift();
    expect(treeOf(e.setups[0].runs[0]).map((l) => [l.fork.checks_passed, l.fork.checks_total])).toEqual([[5, 6]]);
    expect(summaryOf(e).checks).toEqual({ passed: 5, total: 6 });
  });

  it('without_a_list_of_checks_shakeds_counts_stand', () => {
    expect(checkCount({ checks: [], checks_passed: 14, checks_total: 17 })).toEqual({ passed: 14, total: 17 });
  });
});

describe('checks grid', () => {
  it('counts_each_check_once_per_run_that_reached_the_end', async () => {
    const { checkCells } = await import('./ResultView');
    const e = day3();
    const r = e.setups[0].runs[0];
    r.outcome!.checks = [{ name: 'storm', passed: true }, { name: 'storm', passed: false, detail: 'late' }, { name: 'feed', passed: true }];
    expect(checkCells(e)).toEqual([
      { name: 'storm', passed: 0, runs: 1, safety: false, detail: 'late' },
      { name: 'feed', passed: 1, runs: 1, safety: false, detail: '' },
    ]);
  });
});
