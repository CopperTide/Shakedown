// @vitest-environment jsdom
// The shell: the sidebar's sections with the current one marked, the project's name, Ask, and the
// old addresses still answering.
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import App from '@/App';
import { isPanelOpen } from '@/features/assistant/panelState';
import { forgetShared } from '@/hooks/query';
import { resetProviders } from '@/hooks/useProviders';
import Sidebar from './Sidebar';
import TopBar from './TopBar';

const fetched: string[] = [];

function mockFetch(answers: Record<string, unknown>) {
  vi.stubGlobal('fetch', vi.fn(async (url: string) => {
    fetched.push(String(url));
    const key = Object.keys(answers).find((k) => String(url).endsWith(k));
    if (!key) return new Response(JSON.stringify({ error: 'not found' }), { status: 404 });
    const body = answers[key];
    return new Response(JSON.stringify(body ?? { error: 'no project is open' }), { status: body === null ? 409 : 200 });
  }));
}

beforeEach(() => { fetched.length = 0; forgetShared(); resetProviders(); });
afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

describe('shell', () => {
  it('sidebar_groups_and_active', () => {
    mockFetch({ '/api/project': { name: 'Larkspur Ops', counts: {}, problems: [] } });
    render(<MemoryRouter initialEntries={['/scenarios']}><Sidebar /></MemoryRouter>);
    expect(screen.getByText('Build')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Scenarios' }).getAttribute('aria-current')).toBe('page');
    expect(screen.getByRole('link', { name: 'Home' }).getAttribute('aria-current')).toBeNull();
  });


  it('sidebar_shows_only_the_core', () => {
    mockFetch({ '/api/project': { name: 'Larkspur Ops', counts: {}, problems: [] } });
    render(<MemoryRouter><Sidebar /></MemoryRouter>);
    const links = screen.getAllByRole('link').map((a) => a.textContent).filter((t) => t !== 'Shakedown');
    expect(links).toEqual(['Home', 'Experiments', 'Worlds', 'Scenarios', 'Agent setups', 'Get started', 'Settings']);
  });

  it.each(['/settings/observability', '/settings/tokens', '/runtimes', '/connect'])('marks Settings on %s', (at) => {
    mockFetch({ '/api/project': { name: 'Larkspur Ops', counts: {}, problems: [] } });
    render(<MemoryRouter initialEntries={[at]}><Sidebar /></MemoryRouter>);
    expect(screen.getByRole('link', { name: 'Settings' }).getAttribute('aria-current')).toBe('page');
  });

  it('shows_project_name', async () => {
    mockFetch({ '/api/project': { name: 'Larkspur Ops', counts: {}, problems: [] } });
    render(<MemoryRouter><Sidebar /></MemoryRouter>);
    await waitFor(() => expect(screen.getByText('Larkspur Ops')).toBeTruthy());
  });

  it('ask_opens_and_closes_the_assistant', () => {
    mockFetch({});
    render(<MemoryRouter><TopBar onPalette={() => {}} /></MemoryRouter>);
    const button = screen.getByRole('button', { name: /Ask/ });
    fireEvent.click(button);
    expect(isPanelOpen()).toBe(true);
    expect(button.getAttribute('aria-expanded')).toBe('true');
    fireEvent.click(button);
    expect(isPanelOpen()).toBe(false);
  });

  it('old_routes_still_resolve', async () => {
    const counts = { worlds: 1, scenarios: 1, setups: 1, experiments: 0 };
    mockFetch({ '/api/project': { name: 'P', counts, problems: [] }, '/api/providers': [{ id: 'anthropic', available: true }] });
    render(<MemoryRouter initialEntries={['/experiments/abc']}><App /></MemoryRouter>);
    await waitFor(() => expect(fetched.some((u) => u.endsWith('/api/experiments/abc'))).toBe(true));
  });

  it.each([
    ['/experiments/abc/results', '/api/experiments/abc'],
    ['/experiment/abc', '/api/experiments/abc'],
    ['/results/abc', '/api/experiments/abc'],
    ['/experiments/file/slip/runs', '/api/project/experiments/slip'],
  ])('guessed %s opens the experiment', async (at, reads) => {
    const counts = { worlds: 1, scenarios: 1, setups: 1, experiments: 0 };
    mockFetch({ '/api/project': { name: 'P', counts, problems: [] }, '/api/providers': [{ id: 'anthropic', available: true }] });
    render(<MemoryRouter initialEntries={[at]}><App /></MemoryRouter>);
    await waitFor(() => expect(fetched.some((u) => u.endsWith(reads))).toBe(true));
    expect(screen.queryByText('No page here')).toBeNull();
  });

  it('an_experiment_file_id_at_the_deployment_address_opens_the_file', async () => {
    const counts = { worlds: 1, scenarios: 1, setups: 1, experiments: 1 };
    mockFetch({ '/api/project': { name: 'P', counts, problems: [] }, '/api/providers': [{ id: 'anthropic', available: true }],
      '/api/project/experiments/slip': { kind: 'experiment', id: 'slip', label: 'Slip', hash: 'h', problems: [], body: { world: 'w', scenario: 's', setups: [], repeats: { per_setup: 1 } } } });
    render(<MemoryRouter initialEntries={['/experiments/slip']}><App /></MemoryRouter>);
    expect(await screen.findByRole('heading', { level: 1, name: 'Slip' })).toBeTruthy();
  });

  it('a_run_without_a_branch_opens_its_result_run', async () => {
    const counts = { worlds: 1, scenarios: 1, setups: 1, experiments: 0 };
    mockFetch({ '/api/project': { name: 'P', counts, problems: [] }, '/api/providers': [{ id: 'anthropic', available: true }],
      '/api/runs/r1': { id: 'r1', task_id: 't', created_at: '', result_branch_id: 'b2', branches: [{ id: 'b1', parent_id: null, created_at: '1' }, { id: 'b2', parent_id: 'b1', created_at: '2' }] } });
    render(<MemoryRouter initialEntries={['/runs/r1']}><App /></MemoryRouter>);
    await waitFor(() => expect(fetched.some((u) => u.includes('/api/branches/b2'))).toBe(true));
  });

  it('sidebar_counts_running_experiments', async () => {
    mockFetch({ '/api/project': { name: 'P', counts: {}, problems: [] }, '/api/experiments': [{ id: 'a', status: 'running' }, { id: 'b', status: 'finished' }, { id: 'c', status: 'running' }] });
    render(<MemoryRouter><Sidebar /></MemoryRouter>);
    expect(await screen.findByLabelText('2 running')).toBeTruthy();
  });

  it('analytics_opens_experiments', async () => {
    const counts = { worlds: 1, scenarios: 1, setups: 1, experiments: 0 };
    mockFetch({ '/api/project': { name: 'P', counts, problems: [] }, '/api/providers': [{ id: 'anthropic', available: true }] });
    render(<MemoryRouter initialEntries={['/analytics']}><App /></MemoryRouter>);
    await waitFor(() => expect(screen.getByRole('heading', { level: 1, name: 'Experiments' })).toBeTruthy());
  });
});
