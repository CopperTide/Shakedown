// @vitest-environment jsdom
// Home: your information first. Without a project it points to Get started; with one it shows the
// week, what needs attention, and the project's contents; with no worlds yet it offers the example.
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { forgetShared } from '@/hooks/query';
import type { RunSummary } from '@/model/types';
import { attention, itemsOf, weekStats } from './home';
import HomePage from './HomePage';

const NOW = Date.parse('2026-11-21T12:00:00Z');

function run(id: string, daysAgo: number, status: string): RunSummary {
  const at = new Date(NOW - daysAgo * 86_400_000).toISOString();
  return { id, task_id: 't', created_at: at, branches: [{ id: `${id}b`, run_id: id, parent_id: null, start_seq: null, team: { agents: [] } as never, changes: null, fork_note: null, status: status as never, error: null, created_at: at, ended_at: null }] };
}

const ADDED = { written: [], summary: 's', shows: 'One agent works a real ticket.', experiment: 'order-desk-first-run', agent: { key: 'k', model: 'm' } };

function mockFetch(project: unknown, runs: RunSummary[] = []) {
  const fetch = vi.fn(async (url: string, _init?: RequestInit) => {
    if (String(url).endsWith('/api/project/example')) return new Response(JSON.stringify(ADDED));
    if (String(url).endsWith('/api/project')) {
      return project ? new Response(JSON.stringify(project)) : new Response(JSON.stringify({ error: 'no project is open' }), { status: 409 });
    }
    if (String(url).endsWith('/api/runs')) return new Response(JSON.stringify(runs));
    return new Response(JSON.stringify({ error: 'not found' }), { status: 404 });
  });
  vi.stubGlobal('fetch', fetch);
  return fetch;
}

const EMPTY = { name: 'New', counts: { worlds: 0, scenarios: 0, setups: 0, experiments: 0 }, problems: [] };

beforeEach(() => forgetShared());
afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

describe('home', () => {
  it('week_stats_count_experiments_by_their_result_runs', () => {
    const stats = weekStats([run('a', 1, 'passed'), run('b', 2, 'infra_error'), run('c', 9, 'passed'), run('d', 0, 'running')], NOW);
    expect(stats).toEqual({ items: 3, done: 1, failed: 1, running: 1, doneRate: 0.5 });
  });

  it('a_run_a_fork_finished_counts_as_done_not_failed', () => {
    const r = run('a', 1, 'infra_error');
    const forked: RunSummary = { ...r, result_branch_id: 'ab2', branches: [...r.branches, { ...r.branches[0], id: 'ab2', parent_id: 'ab', status: 'failed', error: null }] };
    expect(weekStats([forked], NOW)).toMatchObject({ done: 1, failed: 0, doneRate: 1 });
    expect(attention([forked])).toEqual([]);
  });

  it('attention_names_the_experiment_and_links_to_it', () => {
    const inExp = (id: string, days: number, status: string, e: RunSummary['experiment']) => ({ ...run(id, days, status), experiment: e });
    const list = attention([
      inExp('a', 3, 'infra_error', { id: 'e1', name: 'Day 2: agents alone', file: 'day-2' }),
      inExp('b', 1, 'budget_exceeded', { id: 'e2', name: 'Old set' }),
      run('c', 2, 'stopped'),
      inExp('d', 0, 'passed', { id: 'e3', name: 'Fine' }),
    ]);
    expect(list.map((i) => [i.name, i.href, i.said.status])).toEqual([
      ['Old set', '/experiments/e2', 'stopped'], ['t', '/runs/c/cb', 'stopped'], ['Day 2: agents alone', '/experiments/file/day-2', 'failed']]);
  });

  it('a_files_deployments_read_as_one_item_worded_by_the_newest', () => {
    const at = (id: string, days: number, status: string, eid: string) => ({ ...run(id, days, status), experiment: { id: eid, name: 'Day 2', file: 'day-2' } });
    const items = itemsOf([at('a', 3, 'infra_error', 'd1'), at('b', 2, 'stopped', 'd2'), at('c', 1, 'passed', 'd3')]);
    expect(items.map((i) => [i.name, i.href, i.said.status])).toEqual([['Day 2', '/experiments/file/day-2', 'done']]);
  });

  it('an_experiments_runs_read_as_one_item', () => {
    const e = { id: 'e1', name: 'Five runs' };
    const runs = [run('a', 1, 'passed'), run('b', 1, 'infra_error')].map((r) => ({ ...r, experiment: e }));
    expect(weekStats(runs, NOW)).toMatchObject({ items: 1, done: 1, failed: 0 });
  });

  it('home_without_project', async () => {
    mockFetch(null);
    render(<MemoryRouter><HomePage /></MemoryRouter>);
    await waitFor(() => expect(screen.getByText('Set up your project')).toBeTruthy());
    expect(screen.getByRole('link', { name: /Get started/ }).getAttribute('href')).toBe('/get-started');
  });

  it('home_with_project', async () => {
    mockFetch({ name: 'Larkspur Ops', counts: { worlds: 1, scenarios: 2, setups: 3, experiments: 1 }, problems: [] });
    render(<MemoryRouter><HomePage /></MemoryRouter>);
    await waitFor(() => expect(screen.getByText('Larkspur Ops')).toBeTruthy());
    expect(screen.getByRole('link', { name: /Agent setups/ }).textContent).toContain('3');
    expect(screen.getByRole('link', { name: /Worlds/ }).getAttribute('href')).toBe('/worlds');
    expect(screen.queryByText('Start from an example')).toBeNull();
  });

  it('home_without_worlds_offers_the_example_and_adds_nothing_until_clicked', async () => {
    const fetch = mockFetch(EMPTY);
    render(<MemoryRouter><HomePage /></MemoryRouter>);
    await waitFor(() => expect(screen.getByText('Start from an example')).toBeTruthy());
    expect(screen.queryByText(/tiny retail order desk/)).toBeNull(); // what it adds shows on hovering the title
    expect(screen.queryByText('Open them below')).toBeNull();
    expect(screen.getByText('Done')).toBeTruthy();
    expect(fetch.mock.calls.some(([url]) => String(url).endsWith('/api/project/example'))).toBe(false);
  });

  it('adding_the_example_confirms_and_opens_its_experiment', async () => {
    const fetch = mockFetch(EMPTY);
    render(<MemoryRouter><Routes><Route path="/" element={<HomePage />} /><Route path="/experiments/file/:id" element={<p>Experiment page</p>} /></Routes></MemoryRouter>);
    fireEvent.click(await screen.findByRole('button', { name: /Add example/ }));
    await waitFor(() => expect(screen.getByText('Experiment page')).toBeTruthy());
    const call = fetch.mock.calls.find(([url]) => String(url).endsWith('/api/project/example'));
    expect(JSON.parse(String(call?.[1]?.body))).toEqual({ confirm: true });
  });
});
