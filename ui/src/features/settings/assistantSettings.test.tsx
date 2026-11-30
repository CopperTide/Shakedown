// @vitest-environment jsdom
// Settings › Assistant: the memory editor (its limit, the save bar, and a change that came too
// late), and the read-only list of skills and problems.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { kitFile } from '@/features/assistant/kit';
import { mockApi } from '@/features/assistant/testing';
import { forgetShared } from '@/hooks/query';
import { onScreen } from '@/hooks/useOnScreen';
import type { Memory } from '@/model/assistant';
import AssistantSettingsPage from './AssistantSettingsPage';
import { MAX_MEMORY, bytesOf, editing, keepMine, refusedFor, takeNewer, tooLong } from './memory';

const M = '/api/assistant/memory';
const memory = (text: string, version: number, folder: string | null = '/home/me/shop'): Memory => ({ folder, text, version });
const KIT = {
  folder: '/home/me/shop',
  skills: [
    { name: 'diagnose-run', description: 'Find out why a run failed.', from: 'built in' },
    { name: 'check-refunds', description: 'Check refunds.', from: 'project' },
    { name: 'acme:triage', description: 'Sort tickets.', from: 'plugin acme' },
  ],
  agents: [{ name: 'tracer', description: 'Follows one trace.', from: 'project', tier: 'fast', tools: ['runs_steps', 'read_run'] }],
  problems: [{ path: 'assistant/skills/Bad/SKILL.md', problem: 'a name is 1 to 40 lowercase letters, digits and dashes' }],
};

afterEach(() => { cleanup(); forgetShared(); vi.unstubAllGlobals(); });

/** The page's answers, with no tool servers (their card has tests of its own). */
const api = (answers: Parameters<typeof mockApi>[0]) => mockApi({ 'GET /api/assistant/servers': { servers: [] }, ...answers });

const show = () => render(<MemoryRouter initialEntries={['/settings/assistant']}><AssistantSettingsPage /></MemoryRouter>);
const field = () => screen.findByRole<HTMLTextAreaElement>('textbox', { name: /Memory|Yours/ });
const type = async (text: string) => fireEvent.change(await field(), { target: { value: text } });
const saveBar = () => screen.queryByRole('region', { name: 'Unsaved changes' });
const save = () => fireEvent.click(within(saveBar()!).getByRole('button', { name: 'Save' }));
const puts = (calls: { method: string; path: string; body: unknown }[]) => calls.filter((c) => c.method === 'PUT' && c.path === M).map((c) => c.body);

describe('the memory', () => {
  it('counts bytes, not characters, against the 4 KB', () => {
    expect(MAX_MEMORY).toBe(4096);
    expect(bytesOf('ab')).toBe(2);
    expect(bytesOf('é€')).toBe(5);
    expect(tooLong('x'.repeat(4096))).toBeNull();
    expect(tooLong('x'.repeat(4098))).toBe('The memory holds at most 4,096 bytes. Shorten it by 2, then save.');
  });
  it('after a late save, keeps both texts until the person picks one', () => {
    const mine = { ...editing(memory('old', 2)), draft: 'mine' };
    expect(refusedFor(mine, memory('old', 2))).toBeNull();
    expect(refusedFor(mine, memory('mine', 3))).toEqual(editing(memory('mine', 3)));
    const both = refusedFor(mine, memory('theirs', 3))!;
    expect(both).toEqual({ base: memory('old', 2), draft: 'mine', newer: memory('theirs', 3) });
    expect(keepMine(both)).toEqual({ base: memory('theirs', 3), draft: 'mine', newer: null });
    expect(takeNewer(both)).toEqual(editing(memory('theirs', 3)));
  });

  it('is edited with the save bar, saved with its version, and says it is unsaved meanwhile', async () => {
    const calls = api({ [`GET ${M}`]: memory('Prefer cheap models.', 2), [`PUT ${M}`]: (b: unknown) => memory((b as Memory).text, 3), 'GET /api/assistant/kit': KIT });
    show();
    expect((await field()).value).toBe('Prefer cheap models.');
    expect(screen.getByText('20 of 4,096 bytes')).toBeTruthy();
    expect(screen.getByText('Version 2')).toBeTruthy();
    expect(screen.getByText('For /home/me/shop')).toBeTruthy();
    expect(saveBar()).toBeNull();
    await type('Prefer cheap models. Name worlds after rivers.');
    expect(onScreen()).toContain('Unsaved changes: yes');
    save();
    await waitFor(() => expect(screen.getByText('Version 3')).toBeTruthy());
    expect(puts(calls)).toEqual([{ text: 'Prefer cheap models. Name worlds after rivers.', version: 2 }]);
    expect(saveBar()).toBeNull();
  });

  it('keeps what is typed while a save is on its way, against the version that was saved', async () => {
    let answer: (m: Memory) => void = () => {};
    const calls = api({
      [`GET ${M}`]: memory('Old.', 2),
      [`PUT ${M}`]: (b: unknown) => ((b as Memory).version === 2 ? new Promise<Memory>((done) => { answer = done; }) : memory((b as Memory).text, 4)),
      'GET /api/assistant/kit': KIT,
    });
    show();
    await type('Mine.');
    save();
    await waitFor(() => expect(puts(calls)).toHaveLength(1));
    await type('Mine. And more.');
    answer(memory('Mine.', 3));
    await waitFor(() => expect(screen.getByText('Version 3')).toBeTruthy());
    expect((await field()).value).toBe('Mine. And more.');
    expect(saveBar()).toBeTruthy();
    save();
    await waitFor(() => expect(screen.getByText('Version 4')).toBeTruthy());
    expect(puts(calls).at(-1)).toEqual({ text: 'Mine. And more.', version: 3 });
  });

  it('keeps what is typed while a refused save reads the newer text, beside it', async () => {
    let reads = 0;
    let answer: (m: Memory) => void = () => {};
    api({
      [`GET ${M}`]: () => (reads++ ? new Promise<Memory>((done) => { answer = done; }) : memory('Old.', 3)),
      [`PUT ${M}`]: [409, { error: 'The memory changed since it was read, so nothing was saved.' }],
      'GET /api/assistant/kit': KIT,
    });
    show();
    await type('Mine.');
    save();
    await waitFor(() => expect(reads).toBe(2));
    await type('Mine, and more.');
    answer(memory('Theirs.', 4));
    expect((await screen.findByLabelText('The newer memory')).textContent).toBe('Theirs.');
    expect((await field()).value).toBe('Mine, and more.');
  });

  it('Discard puts back what was saved', async () => {
    const calls = api({ [`GET ${M}`]: memory('Keep this.', 1), 'GET /api/assistant/kit': KIT });
    show();
    await type('Something else');
    fireEvent.click(within(saveBar()!).getByRole('button', { name: 'Discard' }));
    expect((await field()).value).toBe('Keep this.');
    expect(saveBar()).toBeNull();
    expect(puts(calls)).toEqual([]);
  });

  it('a change that came first is never overwritten: both show, and the person picks', async () => {
    let reads = 0;
    const calls = api({
      [`GET ${M}`]: () => (reads++ ? memory('Theirs, saved by the assistant.', 4) : memory('Old.', 3)),
      [`PUT ${M}`]: (b: unknown) => ((b as Memory).version === 3 ? [409, { error: 'The memory changed since it was read, so nothing was saved.' }] : memory((b as Memory).text, 5)),
      'GET /api/assistant/kit': KIT,
    });
    show();
    await type('Mine.');
    save();
    expect((await screen.findByRole('alert')).textContent).toMatch(/changed while you edited it, so nothing was saved/);
    expect(screen.getByLabelText('The newer memory').textContent).toBe('Theirs, saved by the assistant.');
    expect(screen.getByText('Saved meanwhile · version 4')).toBeTruthy();
    expect((await field()).value).toBe('Mine.');
    expect(puts(calls)).toEqual([{ text: 'Mine.', version: 3 }]);
    fireEvent.click(screen.getByRole('button', { name: 'Keep mine' }));
    expect(screen.queryByLabelText('The newer memory')).toBeNull();
    expect((await field()).value).toBe('Mine.');
    save();
    await waitFor(() => expect(screen.getByText('Version 5')).toBeTruthy());
    expect(puts(calls).at(-1)).toEqual({ text: 'Mine.', version: 4 });
  });

  it('the newer text can be taken instead, which drops the draft', async () => {
    let reads = 0;
    api({
      [`GET ${M}`]: () => (reads++ ? memory('Theirs.', 4) : memory('Old.', 3)),
      [`PUT ${M}`]: [409, { error: 'The memory changed since it was read, so nothing was saved.' }],
      'GET /api/assistant/kit': KIT,
    });
    show();
    await type('Mine.');
    save();
    fireEvent.click(await screen.findByRole('button', { name: 'Use the newer text' }));
    expect((await field()).value).toBe('Theirs.');
    expect(screen.getByText('Version 4')).toBeTruthy();
    expect(saveBar()).toBeNull();
  });

  it('a refusal for another reason is said as shaked says it, and the draft stays', async () => {
    api({
      [`GET ${M}`]: memory('Old.', 3),
      [`PUT ${M}`]: [409, { error: 'The memory is kept for a project folder, and none is open.' }],
      'GET /api/assistant/kit': KIT,
    });
    show();
    await type('Mine.');
    save();
    expect((await screen.findByRole('alert')).textContent).toBe('The memory is kept for a project folder, and none is open.');
    expect((await field()).value).toBe('Mine.');
    expect(screen.queryByLabelText('The newer memory')).toBeNull();
  });

  it('more than 4 KB is shown as too long and never sent', async () => {
    const calls = api({ [`GET ${M}`]: memory('', 0), 'GET /api/assistant/kit': KIT });
    show();
    expect(await screen.findByText('Nothing kept yet')).toBeTruthy();
    await type('€'.repeat(1366));
    expect(screen.getByText('4,098 of 4,096 bytes').className).toContain('text-alarm');
    expect((await field()).getAttribute('aria-invalid')).toBe('true');
    save();
    expect(screen.getByRole('alert').textContent).toBe('The memory holds at most 4,096 bytes. Shorten it by 2, then save.');
    expect(puts(calls)).toEqual([]);
  });

  it('says why it can’t load, and tries again; without a project folder there is nothing to edit', async () => {
    let fail = true;
    api({ [`GET ${M}`]: () => (fail ? [403, { error: 'The assistant is for people on their own shaked.' }] : memory('', 0, null)), 'GET /api/assistant/kit': KIT });
    show();
    expect(await screen.findByText('The assistant is for people on their own shaked.')).toBeTruthy();
    fail = false;
    fireEvent.click(screen.getAllByRole('button', { name: 'Try again' })[0]);
    expect(await screen.findByText(/No project folder is open/)).toBeTruthy();
    expect(screen.queryByRole('textbox')).toBeNull();
  });
});

describe('skills', () => {
  it('lists each with where it is, and the files left out with their problem', async () => {
    api({ [`GET ${M}`]: memory('', 0), 'GET /api/assistant/kit': KIT });
    show();
    expect(await screen.findByText('Project files in /home/me/shop/assistant')).toBeTruthy();
    expect(screen.getByText('/diagnose-run')).toBeTruthy();
    expect(screen.getByText('Ships with Shakedown')).toBeTruthy();
    expect(screen.getByText('assistant/skills/check-refunds/SKILL.md')).toBeTruthy();
    expect(screen.getByText('assistant/plugins/acme/skills/triage/SKILL.md')).toBeTruthy();
    expect(screen.getByText('assistant/skills/Bad/SKILL.md')).toBeTruthy();
    expect(screen.getByText('a name is 1 to 40 lowercase letters, digits and dashes')).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Delete|Edit/ })).toBeNull();
  });
  it('lists subagents with their file, tier and tools, and says what they are', async () => {
    api({ [`GET ${M}`]: memory('', 0), 'GET /api/assistant/kit': KIT });
    show();
    expect(await screen.findByText('tracer')).toBeTruthy();
    expect(screen.getByText('assistant/agents/tracer.md · fast tier · tools: runs_steps, read_run')).toBeTruthy();
    // A tap on the card's title shows its explanation.
    const title = 'Skills and subagents';
    fireEvent.pointerUp(within(screen.getByRole('heading', { name: title, level: 3 })).getByText(title));
    expect(document.body.textContent).toContain('start a question with /name');
    expect(document.body.textContent).toContain('Subagents look into one thing and report back. They can only read.');
  });
  it('without a project, only the built-in ones; and loading, empty and failed say so', async () => {
    let answer: (v: unknown) => void = () => {};
    api({ [`GET ${M}`]: memory('', 0), 'GET /api/assistant/kit': () => new Promise((r) => { answer = r; }) });
    show();
    expect(await screen.findByText('Loading skills and subagents…')).toBeTruthy();
    // A kit from an older shaked has no subagents at all.
    await act(async () => answer({ folder: null, skills: [KIT.skills[0]], problems: [] }));
    expect(screen.getByText('Built in only: no project folder is open')).toBeTruthy();
    expect(screen.getByText('No subagents.')).toBeTruthy();
    expect(screen.queryByText('Left out')).toBeNull();
    cleanup();
    api({ [`GET ${M}`]: memory('', 0), 'GET /api/assistant/kit': [500, { error: 'The disk is full' }] });
    show();
    expect(await screen.findByText('The disk is full')).toBeTruthy();
  });
  it('names the file of a plugin’s skill even when its name lacks the plugin', () => {
    expect(kitFile('agent', { name: 'x', description: '', from: 'plugin acme' })).toBe('assistant/plugins/acme/agents/x.md');
    expect(kitFile('skill', { name: 'x', description: '', from: 'built in' })).toBeNull();
  });
});

describe('the page', () => {
  it('is a tab of the settings, marked as the one open', async () => {
    api({ [`GET ${M}`]: memory('', 0), 'GET /api/assistant/kit': KIT });
    show();
    expect(screen.getByRole('link', { name: 'Assistant' }).getAttribute('aria-current')).toBe('page');
    await screen.findByText('Nothing kept yet');
  });
});
