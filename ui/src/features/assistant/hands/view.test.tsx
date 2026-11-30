// @vitest-environment jsdom
// What the person sees while the assistant uses the page, through the real dock: the bar with Stop,
// the note with Next, the narrow panel making room, the card that lists the steps, and a page the
// assistant opened that starts nothing by itself.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { Link, MemoryRouter, Route, Routes, useSearchParams } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useReview } from '@/features/review/useReview';
import { forgetShared } from '@/hooks/query';
import { reportOnScreen } from '@/hooks/useOnScreen';
import type { Item, SessionView } from '@/model/assistant';
import { UNSAVED_WARNING } from '../approvals';
import AssistantDock from '../AssistantDock';
import { assistant } from '../AssistantStore';
import { isPanelOpen, setPanelOpen } from '../panelState';
import { readScreen, shareScreen } from '../screen/useScreen';
import { FakeStream, READY, mockApi, tool, user, view } from '../testing';
import { look } from './look';
import { TAB } from './tab';

const S = '/api/assistant/sessions/s1';
const REVIEW = '/api/branches/b/review';
let wide = true;

beforeEach(() => {
  wide = true;
  forgetShared();
  localStorage.clear();
  shareScreen(true); // forgets what the person did in earlier tests
  vi.stubGlobal('matchMedia', () => ({ matches: wide, addEventListener: () => {}, removeEventListener: () => {} }));
  vi.stubGlobal('requestAnimationFrame', (f: () => void) => setTimeout(f, 0));
});
afterEach(() => {
  act(() => { assistant.start(null); setPanelOpen(false); });
  cleanup();
  vi.unstubAllGlobals();
});

/** A review that starts by itself, as the run and comparison pages have. */
function Reviewed() {
  const { stored } = useReview({ kind: 'run', branch: 'b' }, true, true);
  return <p>Review: {stored ? 'started' : 'none'}</p>;
}

/** A page that shows what its query names, as the comparison of experiments and `/run` do. */
function ByQuery() {
  const [q] = useSearchParams();
  const branch = q.get('branch') ?? q.get('ids') ?? '';
  const { stored } = useReview(branch ? { kind: 'run', branch } : null, true, true);
  return <p>Review of {branch}: {stored ? 'started' : 'none'}</p>;
}

function App() {
  return (
    <AssistantDock>
      <h1>Runs</h1><button type="button">Deploy</button><Link to="/elsewhere">Elsewhere</Link><Link to="/review">Review page</Link>
      <Link to="/experiments/compare?ids=a">Compare a</Link><Link to="/run">Run once</Link><Link to="/run?run=r&branch=e">Run e</Link>
      <Routes>
        <Route path="/review" element={<Reviewed />} /><Route path="/experiments/compare" element={<ByQuery />} /><Route path="/run" element={<ByQuery />} />
        <Route path="*" element={null} />
      </Routes>
    </AssistantDock>
  );
}

const BASE = {
  'GET /api/assistant': READY, 'GET /api/assistant/sessions': [], [`GET ${S}`]: view([]),
  [`GET ${REVIEW}`]: [404, { error: 'none' }], [`POST ${REVIEW}`]: { status: 'running' },
};
const reviewed = (calls: { method: string; path: string }[]) => calls.some((c) => c.method === 'POST' && c.path === REVIEW);

/** The app with conversation s1 running and waiting for this tab to do `todo` (worked out once the page is drawn). */
async function waitingFor(todo: unknown, more: Record<string, unknown> = {}, items: Item[] = [user(1)], session: Partial<SessionView> = {}, at = '/runs') {
  const take = () => ({ do: typeof todo === 'function' ? (todo as () => unknown)() : todo, agreed: true, warned: false });
  const calls = mockApi({ ...BASE, [`POST ${S}/ui/c1/take`]: take, [`POST ${S}/ui/c1`]: {}, [`POST ${S}/stop`]: {}, ...more });
  render(<MemoryRouter initialEntries={[at]}><App /></MemoryRouter>);
  act(() => { setPanelOpen(true); assistant.start('s1'); });
  await waitFor(() => expect(FakeStream.open.length).toBeGreaterThan(0));
  act(() => FakeStream.last.session(view(items, { running: true, ui: [{ call: 'c1', page: TAB }], ...session })));
  return calls;
}

const resultOf = (calls: { path: string; body: unknown }[]) => (calls.find((c) => c.path === `${S}/ui/c1`)?.body as { result?: unknown } | undefined)?.result;

describe('while the assistant uses the page', () => {
  it('says so, shows its note, and goes on when the person presses Next, which has the focus', async () => {
    const calls = await waitingFor({ point: { note: 'Press Deploy to start it.', wait: true } });
    expect(await screen.findByText('The assistant is using this page')).toBeTruthy();
    const note = await screen.findByRole('dialog', { name: 'The assistant points here' });
    expect(note.textContent).toContain('Press Deploy to start it.');
    expect(note.closest('[data-assistant]')).toBeTruthy();
    const next = screen.getByRole('button', { name: 'Next' });
    await waitFor(() => expect(document.activeElement).toBe(next));
    fireEvent.click(next);
    await waitFor(() => expect(resultOf(calls)).toMatchObject({ look: { title: 'Runs' } }), { timeout: 3000 });
    expect(screen.queryByText('The assistant is using this page')).toBeNull();
    expect(screen.queryByRole('dialog', { name: 'The assistant points here' })).toBeNull();
  });
  it('marks the control it points at, and answers at once when it doesn’t wait', async () => {
    const calls = await waitingFor(() => {
      const seen = look();
      return { point: { control: seen.controls.find((c) => c.name === 'Deploy'), note: 'This starts it.', wait: false, path: seen.path } };
    });
    await waitFor(() => expect(resultOf(calls)).toEqual({}));
    expect(screen.getByRole('dialog', { name: 'The assistant points here' }).textContent).toContain('This starts it.');
    expect(document.querySelector('[data-assistant][aria-hidden="true"].ring-2')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Got it' }));
    expect(screen.queryByRole('dialog', { name: 'The assistant points here' })).toBeNull();
  });
  it('Stop ends the work and the answer', async () => {
    const calls = await waitingFor({ point: { note: 'Here', wait: true } });
    const bar = (await screen.findByText('The assistant is using this page')).parentElement!;
    fireEvent.click(within(bar).getByRole('button', { name: 'Stop' }));
    await waitFor(() => expect(calls.some((c) => c.path === `${S}/stop`)).toBe(true));
    await waitFor(() => expect(screen.queryByText('The assistant is using this page')).toBeNull());
    expect(resultOf(calls)).toBeUndefined();
  });
  it('Esc closes a note', async () => {
    const calls = await waitingFor({ point: { note: 'Here', wait: true } });
    fireEvent.keyDown(await screen.findByRole('button', { name: 'Next' }), { key: 'Escape' });
    await waitFor(() => expect(resultOf(calls)).toMatchObject({ error: expect.stringContaining('closed the note') }));
  });
  it('the note goes when its request is withdrawn', async () => {
    await waitingFor({ point: { note: 'Here', wait: true } });
    await screen.findByRole('dialog', { name: 'The assistant points here' });
    act(() => FakeStream.last.send({ type: 'ui', requests: [] }));
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'The assistant points here' })).toBeNull());
  });
  it('a narrow panel makes room while it works, and comes back after', async () => {
    wide = false;
    const calls = await waitingFor({ look: {} });
    await waitFor(() => expect(isPanelOpen()).toBe(false));
    await waitFor(() => expect(resultOf(calls)).toMatchObject({ look: { lines: expect.arrayContaining(['# Runs']) } }), { timeout: 3000 });
    expect(isPanelOpen()).toBe(true);
  });
});

describe('the panel', () => {
  it('opens its hints on its own surface, where the assistant never reads', async () => {
    await waitingFor({ look: {} }, {}, [user(1)], { ui: [], title: '' });
    const heading = await screen.findByRole('heading', { level: 2, name: 'Assistant' });
    fireEvent.pointerEnter(heading.querySelector('span')!, { pointerType: 'mouse' });
    const hint = await screen.findByText(/It asks before it changes files/);
    expect(hint.closest('[data-assistant]')).toBeTruthy();
    expect(look().lines.join('\n')).not.toMatch(/It asks before/);
  });
});

describe('a page the assistant opened', () => {
  it('starts no review by itself, until the person goes to another page', async () => {
    const calls = await waitingFor({ open: { path: '/review' } });
    await waitFor(() => expect(resultOf(calls)).toBeDefined(), { timeout: 3000 });
    expect(screen.getByText('Review: none')).toBeTruthy();
    expect(calls.some((c) => c.path === REVIEW)).toBe(true);
    expect(reviewed(calls)).toBe(false);
    fireEvent.click(screen.getByText('Elsewhere'));
    fireEvent.click(screen.getByText('Review page'));
    await waitFor(() => expect(reviewed(calls)).toBe(true));
  });
  it.each([
    ['/experiments/compare?ids=a', '/experiments/compare?ids=c', 'c'],
    ['/run', '/run?run=r&branch=d', 'd'],
  ])('starts no review by itself when only its query changed: from %s to %s', async (from, to, b) => {
    const started = (calls: { method: string; path: string }[], branch: string) =>
      calls.some((c) => c.method === 'POST' && c.path === `/api/branches/${branch}/review`);
    const calls = await waitingFor({ open: { path: to } }, {}, [user(1)], {}, from);
    await waitFor(() => expect(resultOf(calls)).toBeDefined(), { timeout: 3000 });
    expect(screen.getByText(`Review of ${b}: none`)).toBeTruthy();
    expect(started(calls, b)).toBe(false);
    fireEvent.click(screen.getByText('Run e'));
    await waitFor(() => expect(started(calls, 'e')).toBe(true));
  });
  it('is not something the person did', async () => {
    const calls = await waitingFor({ open: { path: '/elsewhere' } }, { [`POST ${S}/messages`]: { running: true } });
    await waitFor(() => expect(resultOf(calls)).toBeDefined(), { timeout: 3000 });
    expect(readScreen().recent).not.toContain('opened /elsewhere');
    fireEvent.click(screen.getByText('Review page'));
    expect(readScreen().recent.slice(-2)).toEqual(['clicked "Review page"', 'opened /review']);
  });
});

describe('the card for using the page', () => {
  // As shaked words them.
  const facts = ['On the page /runs:', '1. Click the button "Deploy"', '2. Type "x" into the textbox "Note"'];
  const waiting = tool(2, 'app_act', { steps: [{}, {}] }, { state: 'waiting', approval: { access: 'app', facts } });

  it('lists the steps in order, and warns when the page holds unsaved work', async () => {
    await waitingFor({ look: {} }, {}, [user(1), waiting], { ui: [] });
    const card = await screen.findByRole('group', { name: 'What would happen' });
    expect([...card.querySelectorAll('li')].map((li) => li.textContent)).toEqual(facts);
    expect(screen.getByRole('button', { name: 'Do 2 steps' })).toBeTruthy();
    expect(screen.queryByText(UNSAVED_WARNING)).toBeNull();
    act(() => reportOnScreen('form', 'Unsaved changes: yes'));
    act(() => FakeStream.last.session(view([user(1), { ...waiting }], { running: true })));
    expect(await screen.findByText(UNSAVED_WARNING)).toBeTruthy();
    act(() => reportOnScreen('form', null));
  });
});
