// @vitest-environment jsdom
// The `/` menu of skills in the composer: when it opens, how it filters, the keys, and what it
// leaves alone (paths, an input method, Enter to send).
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { forgetShared } from '@/hooks/query';
import AssistantDock from './AssistantDock';
import { assistant } from './AssistantStore';
import { kitOf, skillsMatching, slashQuery } from './kit';
import { isPanelOpen, setPanelOpen } from './panelState';
import { READY, mockApi, view } from './testing';

const S = '/api/assistant/sessions';
const KIT = {
  folder: '/home/me/shop',
  skills: [
    { name: 'diagnose-run', description: 'Find out why a run failed.', from: 'built in' },
    { name: 'improve-team', description: 'Make a team better or cheaper.', from: 'built in' },
    { name: 'check-refunds', description: 'Check that refunds diagnose the run.', from: 'project' },
  ],
  agents: [],
  problems: [{ path: 'assistant/skills/Bad/SKILL.md', problem: 'a name is 1 to 40 lowercase letters, digits and dashes' }],
};
const BASE = { 'GET /api/assistant': READY, [`POST ${S}`]: view([]), [`POST ${S}/s1/messages`]: { running: true }, [`GET ${S}`]: [], 'GET /api/assistant/kit': KIT };

beforeEach(() => {
  forgetShared();
  localStorage.clear();
  vi.stubGlobal('matchMedia', () => ({ matches: true, addEventListener: () => {}, removeEventListener: () => {} }));
});
afterEach(() => {
  act(() => { assistant.start(null); assistant.setDraft(''); setPanelOpen(false); });
  cleanup();
  vi.unstubAllGlobals();
});

async function openPanel() {
  render(<MemoryRouter initialEntries={['/runs']}><AssistantDock><p>Page</p></AssistantDock></MemoryRouter>);
  act(() => setPanelOpen(true));
  return screen.findByLabelText<HTMLTextAreaElement>('Ask the assistant');
}
const type = (field: HTMLElement, words: string) => fireEvent.change(field, { target: { value: words } });
const key = (field: HTMLElement, k: string, more = {}) => fireEvent.keyDown(field, { key: k, ...more });
const options = () => screen.queryAllByRole('option').map((o) => o.textContent);
const sent = (calls: { path: string }[]) => calls.filter((c) => c.path.endsWith('/messages')).length;

describe('the slash in a question', () => {
  it('names a skill only at the very start, and never in a path or after the name', () => {
    expect(slashQuery('/')).toBe('');
    expect(slashQuery('/diag')).toBe('diag');
    expect(slashQuery('/acme:check-x')).toBe('acme:check-x');
    for (const text of ['', 'why /diag', ' /diag', '/Users/me/run.log', '/diagnose-run why?', '/diag\n', '/ ']) expect(slashQuery(text)).toBeNull();
  });
  it('matches the name first, then the description', () => {
    const { skills } = kitOf(KIT);
    expect(skillsMatching(skills, 'diag').map((s) => s.name)).toEqual(['diagnose-run', 'check-refunds']);
    expect(skillsMatching(skills, '').map((s) => s.name)).toEqual(['check-refunds', 'diagnose-run', 'improve-team']);
    expect(skillsMatching(skills, 'nothing')).toEqual([]);
  });
  it('reads a kit tolerantly: one odd entry is left out, never the whole list', () => {
    const kit = kitOf({ skills: [{ name: 'a' }, null, { description: 'no name' }], agents: [{ name: 'x', tools: ['runs_list', 3] }], problems: 'oops' });
    expect(kit).toEqual({
      folder: null, skills: [{ name: 'a', description: '', from: '' }],
      agents: [{ name: 'x', description: '', from: '', tier: '', tools: ['runs_list'] }], problems: [],
    });
    expect(kitOf(null)).toEqual({ folder: null, skills: [], agents: [], problems: [] });
  });
});

describe('the skill menu', () => {
  it('opens on /, filters as you type, and Enter fills in the name without sending', async () => {
    const calls = mockApi(BASE);
    const field = await openPanel();
    expect(field.getAttribute('aria-expanded')).toBe('false');
    type(field, '/');
    await screen.findByRole('listbox', { name: 'Skills' });
    expect(options()).toEqual([
      expect.stringContaining('/check-refunds'), expect.stringContaining('/diagnose-run'), expect.stringContaining('/improve-team'),
    ]);
    expect(screen.getByText('project')).toBeTruthy();
    expect(screen.getByText(/1 file left out/)).toBeTruthy();
    expect(screen.getByText(/lowercase letters, digits and dashes/)).toBeTruthy();
    type(field, '/imp');
    expect(options()).toEqual([expect.stringContaining('/improve-team')]);
    key(field, 'Enter');
    expect(field.value).toBe('/improve-team ');
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(sent(calls)).toBe(0);
    type(field, '/improve-team cut the cost');
    key(field, 'Enter');
    await waitFor(() => expect(sent(calls)).toBe(1));
  });

  it('works with arrows and Tab, and tells a screen reader which option is active', async () => {
    mockApi(BASE);
    const field = await openPanel();
    type(field, '/');
    await screen.findByRole('listbox');
    expect(field.getAttribute('role')).toBe('combobox');
    expect(field.getAttribute('aria-expanded')).toBe('true');
    expect(field.getAttribute('aria-controls')).toBe(screen.getByRole('listbox').id);
    const activeName = () => document.getElementById(field.getAttribute('aria-activedescendant')!)?.textContent;
    expect(activeName()).toContain('/check-refunds');
    key(field, 'ArrowDown');
    expect(activeName()).toContain('/diagnose-run');
    expect(screen.getByRole('option', { selected: true }).textContent).toContain('/diagnose-run');
    key(field, 'ArrowUp');
    key(field, 'ArrowUp');
    expect(activeName()).toContain('/improve-team');
    expect(screen.getByText('3 skills. Up and down to choose, Enter to fill in.').getAttribute('role')).toBe('status');
    key(field, 'Tab');
    expect(field.value).toBe('/improve-team ');
  });

  it('a click picks one and keeps the focus in the field', async () => {
    mockApi(BASE);
    const field = await openPanel();
    field.focus();
    type(field, '/di');
    const option = await screen.findByRole('option', { name: /diagnose-run/ });
    expect(fireEvent.mouseDown(option)).toBe(false);
    fireEvent.click(option);
    expect(field.value).toBe('/diagnose-run ');
  });

  it('Escape closes the menu and leaves the panel open; Escape again closes the panel', async () => {
    mockApi(BASE);
    const field = await openPanel();
    type(field, '/');
    await screen.findByRole('listbox');
    key(field, 'Escape');
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(isPanelOpen()).toBe(true);
    type(field, '/d');
    expect(screen.queryByRole('listbox')).toBeNull();
    key(field, 'Escape');
    expect(isPanelOpen()).toBe(false);
  });

  it('leaves Enter to send for a pasted path, a name with no match, and while it loads', async () => {
    let answer: (v: unknown) => void = () => {};
    const calls = mockApi({ ...BASE, 'GET /api/assistant/kit': () => new Promise((r) => { answer = r; }) });
    const field = await openPanel();
    type(field, '/');
    expect(await screen.findByText('Loading skills…')).toBeTruthy();
    key(field, 'Enter');
    await waitFor(() => expect(sent(calls)).toBe(1));
    await act(async () => answer(KIT));
    for (const text of ['/Users/me/run.log', '/zzz']) {
      act(() => assistant.setDraft(text));
      expect(screen.queryByRole('listbox')).toBeNull();
      expect(field.getAttribute('aria-expanded')).toBe('false');
    }
  });

  it('an input method’s keys never pick', async () => {
    mockApi(BASE);
    const field = await openPanel();
    type(field, '/');
    await screen.findByRole('listbox');
    key(field, 'Enter', { isComposing: true });
    key(field, 'ArrowDown', { keyCode: 229 });
    expect(field.value).toBe('/');
    expect(document.getElementById(field.getAttribute('aria-activedescendant')!)?.textContent).toContain('/check-refunds');
  });

  it('says quietly when the skills can’t be loaded, and the question still sends', async () => {
    const calls = mockApi({ ...BASE, 'GET /api/assistant/kit': [500, { error: 'The disk is full' }] });
    const field = await openPanel();
    type(field, '/diagnose-run');
    expect(await screen.findByText(/Skills couldn’t be loaded/)).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    key(field, 'Enter');
    await waitFor(() => expect(sent(calls)).toBe(1));
    expect(calls.find((c) => c.path.endsWith('/messages'))?.body).toMatchObject({ text: '/diagnose-run' });
  });

  it('reads the skills again each time it opens, so one just saved is there', async () => {
    const calls = mockApi(BASE);
    const field = await openPanel();
    type(field, '/');
    await screen.findByRole('listbox');
    type(field, '');
    type(field, '/');
    await screen.findByRole('listbox');
    expect(calls.filter((c) => c.path === '/api/assistant/kit')).toHaveLength(2);
  });
});
