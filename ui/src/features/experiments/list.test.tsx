// @vitest-environment jsdom
// The experiments list: what runs on top, each row its newest deployment's status (a run a fork
// finished reads Done), repeats folded, problems flagged, tick two and Compare.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter, Route, Routes, useLocation } from 'react-router-dom';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { forgetShared } from '@/hooks/query';
import ExperimentsListPage from './ExperimentsListPage';
import { experiment, fork, row, setup } from './fixtures';
import { ordered, rowOf } from './list';

const item = (id: string, extra: Record<string, unknown> = {}) => ({ id, label: id, hash: 'h', problems: [], kind: 'experiment', scenario: 's', setups: 1, world: 'w', parent: null, ...extra });
const listed = (id: string, file: string | null, at: string, status = 'finished') => ({ id, name: file ?? id, created_at: `2026-11-${at}T04:00:00Z`, project_experiment: file, status, setups: [] });

const LOST = 'model call failed (502): upstream request failed';
const DETAILS: Record<string, unknown> = {
  d3: experiment('d3', [setup('S', [row('r3', [fork('b0', null, 'infra_error', { error: LOST }), fork('b01', 'b0', 'failed', { checks_passed: 14, checks_total: 17, cost_usd: 0.9 })])])]),
  d1: experiment('d1', [setup('S', [row('r1', [fork('c0', null, 'failed', { checks_passed: 11, checks_total: 17 })])])]),
  d1old: experiment('d1old', [setup('S', [row('r0', [fork('e0', null, 'infra_error', { error: 'ToolError: refused' })])])]),
  live: experiment('live', [setup('S', [row('r9', [fork('f0', null, 'running', { world_end: '14:20', cost_usd: 0.12 })])])], { status: 'running', ended_at: null, max_cost_usd: 0.5 }),
};

function mockFetch(items: unknown[], db: unknown[]) {
  vi.stubGlobal('fetch', vi.fn(async (url: string) => {
    const u = String(url);
    if (u.endsWith('/api/project/experiments')) return new Response(JSON.stringify({ items }));
    if (u.endsWith('/api/experiments')) return new Response(JSON.stringify(db));
    const one = /\/api\/experiments\/([^/]+)$/.exec(u);
    if (one && DETAILS[one[1]]) return new Response(JSON.stringify(DETAILS[one[1]]));
    return new Response(JSON.stringify({ error: 'not found' }), { status: 404 });
  }));
}

function Where() { const l = useLocation(); return <output>{l.pathname + l.search}</output>; }

const show = () => render(<MemoryRouter initialEntries={['/experiments']}><Routes>
  <Route path="/experiments" element={<ExperimentsListPage />} /><Route path="*" element={<Where />} />
</Routes></MemoryRouter>);

afterEach(() => { cleanup(); vi.unstubAllGlobals(); forgetShared(); });

describe('experiments list', () => {
  it('children_follow_parent_for_a_scenarios_experiments', () => {
    const rows = ordered([rowOf(item('b', { parent: 'a' }) as never), rowOf(item('c') as never), rowOf(item('a') as never)]);
    expect(rows.map((r) => [r.id, r.depth])).toEqual([['a', 0], ['b', 1], ['c', 0]]);
  });

  it('running_first_then_newest_with_status_from_the_result_run', async () => {
    mockFetch([item('day3'), item('day1'), item('tools')], [listed('d3', 'day3', '29'), listed('d1', 'day1', '28'), listed('live', 'tools', '27', 'running')]);
    show();
    const running = await screen.findByRole('region', { name: 'Running' });
    expect(within(running).getByRole('link', { name: /tools/ })).toBeTruthy();
    expect(await within(running).findByText('14:20')).toBeTruthy();
    const day3 = await screen.findByRole('link', { name: /day3/ });
    await waitFor(() => expect(day3.textContent).toContain('Done'));
    expect(day3.textContent).toContain('14/17');
    expect(day3.getAttribute('href')).toBe('/experiments/file/day3');
    const links = screen.getAllByRole('link').map((a) => a.getAttribute('href'));
    expect(links.indexOf('/experiments/file/tools')).toBeLessThan(links.indexOf('/experiments/file/day3'));
  });

  it('folds_earlier_attempts_and_opens_them', async () => {
    mockFetch([item('day1')], [listed('d1', 'day1', '28'), listed('d1old', 'day1', '20')]);
    show();
    const fold = await screen.findByRole('button', { name: /1 earlier/ });
    expect(screen.queryByRole('link', { name: /Tool error/ })).toBeNull();
    fireEvent.click(fold);
    const earlier = await screen.findByRole('link', { name: /Tool error/ });
    expect(earlier.getAttribute('href')).toBe('/experiments/d1old');
  });

  it('ticks_two_and_compares', async () => {
    mockFetch([item('day3'), item('day1')], [listed('d3', 'day3', '29'), listed('d1', 'day1', '28')]);
    show();
    const compare = await screen.findByRole('button', { name: /Compare/ });
    expect((compare as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(await screen.findByRole('checkbox', { name: 'Tick day3' }));
    fireEvent.click(screen.getByRole('checkbox', { name: 'Tick day1' }));
    fireEvent.click(screen.getByRole('button', { name: 'Compare 2' }));
    expect(screen.getByRole('status').textContent).toBe('/experiments/compare?ids=d3,d1');
  });

  it('filters_by_status_and_flags_problems', async () => {
    mockFetch([item('day3', { problems: [{ pointer: '/world', message: 'no world named gone' }] }), item('fresh')], [listed('d3', 'day3', '29')]);
    show();
    expect(await screen.findByLabelText('1 problems')).toBeTruthy();
    expect(screen.getByRole('link', { name: /fresh/ }).textContent).toContain('Not run');
    await screen.findByText('14/17');
    fireEvent.click(screen.getByRole('radio', { name: 'Failed' }));
    expect(screen.queryByRole('link', { name: /day3/ })).toBeNull();
    fireEvent.click(screen.getByRole('radio', { name: 'Done' }));
    expect(screen.getByRole('link', { name: /day3/ })).toBeTruthy();
    expect(screen.queryByRole('link', { name: /fresh/ })).toBeNull();
  });

  it('empty_project_offers_new', async () => {
    mockFetch([], []);
    show();
    expect(await screen.findByText('No experiments yet')).toBeTruthy();
    expect(screen.getAllByRole('link', { name: /New/ })[0].getAttribute('href')).toBe('/experiments/new');
  });
});
