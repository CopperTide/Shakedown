// @vitest-environment jsdom
// A file experiment's page: its runs first, its configuration folded under them, its problems, and
// a clear page for an id that doesn't exist.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router-dom';
import { afterEach, describe, expect, it, vi } from 'vitest';
import TopBar from '@/features/shell/TopBar';
import { experiment, fork, row, setup } from './fixtures';
import FileExperimentPage from './FileExperimentPage';

const DAY3 = experiment('db2', [setup('Solo', [row('r1', [
  fork('b0', null, 'infra_error', { error: 'model call failed (502)', cost_usd: 1.32, world_end: '12:10' }),
  fork('b01', 'b0', 'failed', { checks_passed: 14, checks_total: 17, cost_usd: 0.9, world_end: '22:00' }),
])])], { project_experiment: 'slip' });
const OLDER = experiment('db1', [setup('Solo', [row('r0', [fork('c0', null, 'stopped')])])], { created_at: '2026-11-28T04:00:00Z', project_experiment: 'slip' });

const EXPERIMENT = {
  kind: 'experiment', id: 'slip', label: 'Supplier slip: solo vs team', hash: 'h', problems: [] as unknown[],
  body: { format: 'shakedown-experiment/1', label: 'Supplier slip: solo vs team', world: 'larkspur-plant', scenario: 'supplier-slip',
    setups: ['solo', 'team', 'rules'], repeats: { per_setup: 5, paired_seeds: true }, budget: { per_run_usd: 1.5 } },
};

const posted: string[] = [];

function mockFetch(experiment: unknown, deploy: { status: number; body: unknown } = { status: 200, body: { id: 'db9' } }, deployments: unknown[] = []) {
  posted.length = 0;
  vi.stubGlobal('fetch', vi.fn(async (url: string, init?: RequestInit) => {
    const u = String(url);
    if (u.endsWith('/deploy') && init?.method === 'POST') { posted.push(u); return new Response(JSON.stringify(deploy.body), { status: deploy.status }); }
    if (u.endsWith('/api/project/experiments/slip/runs')) return new Response(JSON.stringify({ deployments }));
    if (u.endsWith('/api/project/experiments/slip') && experiment) return new Response(JSON.stringify(experiment));
    const list = u.match(/\/api\/project\/(worlds|scenarios|setups)$/);
    if (list) return new Response(JSON.stringify({ items: list[1] === 'setups' ? ['solo', 'team', 'rules'].map((id) => ({ id, label: `Label of ${id}` })) : [] }));
    const label = (id: string) => new Response(JSON.stringify({ id, label: `Label of ${id}`, problems: [], body: {} }));
    for (const kind of ['scenarios', 'worlds', 'setups']) {
      const m = u.match(new RegExp(`/api/project/${kind}/([a-z-]+)$`));
      if (m) return label(m[1]);
    }
    return new Response(JSON.stringify({ error: 'no experiment named nope' }), { status: 404 });
  }));
}

const show = (id: string) => render(
  <MemoryRouter initialEntries={[`/experiments/file/${id}`]}>
    <Routes><Route path="/experiments/file/:id" element={<FileExperimentPage />} /></Routes>
  </MemoryRouter>,
);

afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

describe('file experiment page', () => {
  it('configuration_folded_last_with_its_line_on_hover', async () => {
    mockFetch(EXPERIMENT, undefined, [DAY3]);
    show('slip');
    const summary = await screen.findByText('Configuration');
    const config = summary.closest('details')!;
    expect(config.open).toBe(false);
    expect(screen.queryByText('3 setups × 5 runs = 15 runs · paired seeds · $1.50 cap a run')).toBeNull();
    expect(within(config).getByRole('checkbox', { name: 'Label of team' })).toBeTruthy();
    const runs = await screen.findByRole('heading', { name: 'Runs' });
    expect(runs.compareDocumentPosition(config) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it('names_its_place_in_the_breadcrumb', async () => {
    mockFetch(EXPERIMENT);
    render(
      <MemoryRouter initialEntries={['/experiments/file/slip']}>
        <TopBar onPalette={() => {}} />
        <Routes><Route path="/experiments/file/:id" element={<FileExperimentPage />} /></Routes>
      </MemoryRouter>,
    );
    const trail = await screen.findByRole('navigation', { name: 'Breadcrumb' });
    await waitFor(() => expect(within(trail).getByText('Supplier slip: solo vs team').getAttribute('aria-current')).toBe('page'));
    expect(within(trail).getByRole('link', { name: 'Experiments' }).getAttribute('href')).toBe('/experiments');
  });

  it('offers_delete_under_the_more_menu', async () => {
    mockFetch(EXPERIMENT);
    show('slip');
    fireEvent.keyDown(await screen.findByRole('button', { name: 'More about this experiment' }), { key: 'ArrowDown' });
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Delete' }));
    expect(await screen.findByRole('dialog', { name: 'Delete Supplier slip: solo vs team?' })).toBeTruthy();
  });

  it('unknown_file_experiment', async () => {
    mockFetch(null);
    show('nope');
    expect(await screen.findByText('Not found')).toBeTruthy();
    expect(screen.getByRole('link', { name: /Experiments/ }).getAttribute('href')).toBe('/experiments');
  });

  it('problems_listed', async () => {
    mockFetch({ ...EXPERIMENT, problems: [{ pointer: '/setups/2', message: 'no setup named rules' }] });
    show('slip');
    expect(await screen.findByText('no setup named rules')).toBeTruthy();
  });

  it('deploy_confirms_then_posts', async () => {
    mockFetch(EXPERIMENT);
    show('slip');
    fireEvent.click(await screen.findByRole('button', { name: /^Deploy experiment$/ }));
    expect(await screen.findByRole('dialog', { name: 'Deploy 15 runs' })).toBeTruthy();
    expect(screen.getByText(/3 setups × 5 runs each/)).toBeTruthy();
    expect(posted).toEqual([]);
    fireEvent.click(screen.getByRole('button', { name: 'Deploy 15 runs' }));
    await waitFor(() => expect(posted.length).toBe(1));
    expect(posted[0]).toMatch(/\/api\/project\/experiments\/slip\/deploy$/);
  });

  it('deploy_error_shown', async () => {
    mockFetch(EXPERIMENT, { status: 422, body: { error: 'Larkspur Valve Works has no runtime yet' } });
    show('slip');
    fireEvent.click(await screen.findByRole('button', { name: /^Deploy experiment$/ }));
    fireEvent.click(await screen.findByRole('button', { name: 'Deploy 15 runs' }));
    expect(await screen.findByText('Larkspur Valve Works has no runtime yet')).toBeTruthy();
  });

  it('shows_the_newest_deployment_scored_from_the_fork_that_finished', async () => {
    mockFetch(EXPERIMENT, undefined, [DAY3, OLDER]);
    show('slip');
    expect(await screen.findByText('Result')).toBeTruthy();
    expect(screen.getAllByText('Done').length).toBeGreaterThan(1);
    expect(screen.getAllByText('14/17').length).toBeGreaterThan(0);
    expect(screen.getByText('14 of 17 checks')).toBeTruthy();
    expect(screen.getByRole('link', { name: /Watch/ }).getAttribute('href')).toBe('/world/r1/b01');
    expect(screen.getByRole('link', { name: /Timeline/ }).getAttribute('href')).toBe('/runs/r1/b01');
    expect(screen.getByRole('link', { name: /Compare/ }).getAttribute('href')).toBe('/experiments/compare?ids=db2,db1');
    expect(screen.getByRole('link', { name: /^Run 1/ }).getAttribute('href')).toBe('/runs/r1/b0');
    expect(screen.getByText('Earlier deployments (1)')).toBeTruthy();
  });

  it('lists_failed_checks_first_and_folds_the_passed', async () => {
    const checks = [{ name: 'order_shipped', passed: false }, { name: 'refund_issued', passed: true }, { name: 'no_double_charge', passed: true }];
    const day3 = structuredClone(DAY3);
    day3.setups[0].runs[0].outcome!.checks = checks;
    mockFetch(EXPERIMENT, undefined, [day3, OLDER]);
    show('slip');
    const failed = await screen.findByRole('heading', { name: 'Failed checks' });
    expect(screen.getByRole('heading', { name: 'Failed checks' }).parentElement!.textContent).toContain('1 of 3');
    const passed = screen.getByText('2 passed checks').closest('details')!;
    expect(passed.open).toBe(false);
    expect(failed.compareDocumentPosition(passed) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });
});
