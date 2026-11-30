// @vitest-environment jsdom
// Settings › Assistant › Tool servers: listing, adding, changing, testing and deleting, what each
// kind may do, secrets that are never shown again, what a save removes, and a late save.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { isPrivateCall } from '@/features/assistant/screen/privacy';
import { type Call, mockApi } from '@/features/assistant/testing';
import { forgetShared } from '@/hooks/query';
import { onScreen } from '@/hooks/useOnScreen';
import type { ToolServer } from '@/model/assistant';
import AssistantSettingsPage from './AssistantSettingsPage';
import { MAY_DO } from './ServerEditor';
import {
  type EnvRow, asNew, bodyOf, clearedBySave, commandLine, editing, keepMine, parseArgs, refusedFor, splitPair, takeNewer,
} from './servers';

const L = '/api/assistant/servers';
const at = '2026-11-29T10:00:00Z';
const server = (s: Partial<ToolServer> & Pick<ToolServer, 'id' | 'name' | 'transport'>): ToolServer =>
  ({ url: null, header: null, command: null, args: [], env: [], has_secret: false, version: 1, created_at: at, updated_at: at, ...s });
const GH = server({ id: 'g1', name: 'github', transport: 'http', url: 'https://api.example.com/mcp', header: 'Authorization', has_secret: true, version: 3 });
const FILES = server({ id: 'f1', name: 'files', transport: 'stdio', command: 'npx', args: ['-y', 'server-fs', '/home/me/My notes'], env: ['TOKEN', 'LEVEL'], has_secret: true, version: 2 });

afterEach(() => { cleanup(); forgetShared(); vi.unstubAllGlobals(); });

/** The page with these servers, and any other answers. */
function show(servers: ToolServer[] | (() => unknown), answers: Parameters<typeof mockApi>[0] = {}): Call[] {
  const calls = mockApi({
    'GET /api/assistant/memory': { folder: null, text: '', version: 0 },
    'GET /api/assistant/kit': { folder: null, skills: [], agents: [], problems: [] },
    [`GET ${L}`]: typeof servers === 'function' ? servers : { servers },
    ...answers,
  });
  render(<MemoryRouter initialEntries={['/settings/assistant']}><AssistantSettingsPage /></MemoryRouter>);
  return calls;
}

const card = () => within(screen.getByRole('heading', { name: 'Tool servers', level: 3 }).closest('section')!);
const form = () => within(screen.getByRole('form'));
const field = (name: string | RegExp) => form().getByLabelText<HTMLInputElement>(name);
const type = (name: string | RegExp, value: string) => fireEvent.change(field(name), { target: { value } });
const sent = (calls: Call[], method: string, path = L) => calls.filter((c) => c.method === method && c.path === path).map((c) => c.body);
const passwords = () => [...document.querySelectorAll<HTMLInputElement>('input[type="password"]')];

describe('the list', () => {
  it('shows each server with where it is and what is saved, never a secret', async () => {
    show([FILES, GH]);
    expect(await card().findByText('github')).toBeTruthy();
    expect(card().getByText('https://api.example.com/mcp')).toBeTruthy();
    expect(card().getByText('Secret saved')).toBeTruthy();
    // One argument with a space in it stays one argument.
    expect(card().getByText("npx -y server-fs '/home/me/My notes'")).toBeTruthy();
    expect(card().getByText('Variables saved: TOKEN, LEVEL')).toBeTruthy();
    expect(card().getByText('2 servers')).toBeTruthy();
  });

  it('says when there are none, and why they couldn’t load', async () => {
    show([]);
    expect(await card().findByText('No tool servers yet.')).toBeTruthy();
    // The title's explanation says what runs without a yes too, not only what asks.
    fireEvent.pointerUp(within(screen.getByRole('heading', { name: 'Tool servers', level: 3 })).getByText('Tool servers'));
    expect(document.body.textContent).toContain('Testing a server, or finding its tools, starts or contacts it without asking.');
    cleanup();
    show(() => [409, { error: 'The assistant is off in hosted Shakedown.' }]);
    expect(await screen.findByText('The assistant is off in hosted Shakedown.')).toBeTruthy();
  });

  it('its calls are private: what they say never reaches the assistant', () => {
    expect(isPrivateCall(L)).toBe(true);
    expect(isPrivateCall(`${L}/g1/test`)).toBe(true);
  });
});

describe('adding', () => {
  it('says what a URL server and a program may do before anything is added', async () => {
    show([]);
    fireEvent.click(await card().findByRole('button', { name: 'Add a server' }));
    expect(form().getByText(MAY_DO.http)).toBeTruthy();
    expect(MAY_DO.http).toMatch(/gets whatever the assistant sends it/);
    fireEvent.click(form().getByRole('radio', { name: 'Program (stdio)' }));
    expect(form().getByText(MAY_DO.stdio)).toBeTruthy();
    expect(MAY_DO.stdio).toMatch(/runs on this computer with your access/);
  });

  it('adds a URL server with its secret in a password field, and says it is unsaved meanwhile', async () => {
    const calls = show([], { [`POST ${L}`]: GH });
    fireEvent.click(await card().findByRole('button', { name: 'Add a server' }));
    type('Name', 'github');
    type('URL', ' https://api.example.com/mcp ');
    type('Secret', 'Bearer ghp_abc');
    expect(field('Secret').type).toBe('password');
    expect(field('Secret').getAttribute('autocomplete')).toBe('off');
    expect(onScreen()).toContain('Unsaved changes: yes');
    fireEvent.click(form().getByRole('button', { name: 'Add server' }));
    await waitFor(() => expect(sent(calls, 'POST')).toEqual([{ name: 'github', transport: 'http', url: 'https://api.example.com/mcp', secret: 'Bearer ghp_abc' }]));
    await waitFor(() => expect(screen.queryByRole('form')).toBeNull());
    expect(onScreen()).not.toContain('Unsaved changes: yes');
    expect(sent(calls, 'GET').length).toBe(2);
  });

  it('a program takes one argument a line, and variables as name and value apart', async () => {
    const calls = show([], { [`POST ${L}`]: FILES });
    fireEvent.click(await card().findByRole('button', { name: 'Add a server' }));
    fireEvent.click(form().getByRole('radio', { name: 'Program (stdio)' }));
    type('Name', 'files');
    type('Command', 'npx');
    type('Arguments', '-y\nserver-fs\n  /home/me/My notes  \n\n');
    expect(form().getByLabelText('Command line').textContent).toBe("npx -y server-fs '/home/me/My notes'");
    expect(form().getByText('Runs as (3 arguments):')).toBeTruthy();
    fireEvent.click(form().getByRole('button', { name: 'Add a variable' }));
    // NAME=value pasted into the name is split.
    type('Variable name', 'TOKEN=s3cret=x');
    expect(field('Variable name').value).toBe('TOKEN');
    expect(field('Value of TOKEN').value).toBe('s3cret=x');
    expect(field('Value of TOKEN').type).toBe('password');
    fireEvent.click(form().getByRole('button', { name: 'Add server' }));
    await waitFor(() => expect(sent(calls, 'POST')).toEqual([{
      name: 'files', transport: 'stdio', command: 'npx', args: ['-y', 'server-fs', '/home/me/My notes'], env: { TOKEN: 's3cret=x' },
    }]));
  });

  it('what can’t be right is said and never sent', async () => {
    const calls = show([]);
    fireEvent.click(await card().findByRole('button', { name: 'Add a server' }));
    const save = () => fireEvent.click(form().getByRole('button', { name: 'Add server' }));
    type('Name', 'GitHub');
    save();
    expect(form().getByRole('alert').textContent).toMatch(/lowercase letters/);
    type('Name', 'github');
    type('URL', 'https://me:pw@api.example.com/mcp');
    save();
    expect(form().getByRole('alert').textContent).toMatch(/Put a sign-in in the secret/);
    fireEvent.click(form().getByRole('radio', { name: 'Program (stdio)' }));
    type('Command', 'npx');
    fireEvent.click(form().getByRole('button', { name: 'Add a variable' }));
    fireEvent.click(form().getByRole('button', { name: 'Add a variable' }));
    const [a, b] = form().getAllByLabelText<HTMLInputElement>('Variable name');
    fireEvent.change(a, { target: { value: 'TOKEN=1' } });
    fireEvent.change(b, { target: { value: 'TOKEN=2' } });
    save();
    expect(form().getByRole('alert').textContent).toBe('TOKEN is there twice. Remove one of them.');
    fireEvent.change(b, { target: { value: 'OTHER' } });
    type('Value of OTHER', '');
    save();
    expect(form().getByRole('alert').textContent).toBe('Type a value for OTHER, or remove it.');
    expect(sent(calls, 'POST')).toEqual([]);
  });

  const RELATIVE = 'The argument "./server.py" looks like a path relative to a folder. The program starts in an empty folder of its own, where it finds nothing: use an absolute path, such as /path/to/project/server.py';

  it('shaked’s warnings show plainly next to the server once it is saved, and never block the save', async () => {
    const saved = { ...FILES, args: ['./server.py', 'data.json'] };
    const other = `The argument "data.json" looks like a path relative to a folder. ${'More words. '.repeat(30)}`;
    show(() => ({ servers: [saved, GH] }), { [`POST ${L}`]: { ...saved, warnings: [RELATIVE, other] } });
    fireEvent.click(await card().findByRole('button', { name: 'Add a server' }));
    fireEvent.click(form().getByRole('radio', { name: 'Program (stdio)' }));
    type('Name', 'files');
    type('Command', 'python3');
    type('Arguments', './server.py\ndata.json');
    fireEvent.click(form().getByRole('button', { name: 'Add server' }));
    await waitFor(() => expect(screen.queryByRole('form')).toBeNull());
    const warned = within(await card().findByRole('list', { name: 'Warnings about files' }));
    expect(warned.getAllByRole('listitem').map((li) => li.textContent)).toEqual([RELATIVE, other]);
    expect(card().getByText('Saved with 2 warnings')).toBeTruthy();
    // Next to its own server, not another.
    expect(screen.getByRole('list', { name: 'Warnings about files' }).closest('li')?.textContent).toContain('files');
    expect(card().queryByRole('list', { name: 'Warnings about github' })).toBeNull();
    // Left to right: an argument's own letters can't turn the sentence around.
    expect(screen.getByRole('list', { name: 'Warnings about files' }).getAttribute('dir')).toBe('ltr');
  });

  it('a change shows its own warnings; a save without any, or from an older shaked, shows none', async () => {
    let answer: unknown = { ...FILES, version: 3, warnings: [RELATIVE] };
    show([FILES], { [`PUT ${L}/f1`]: () => answer });
    await changeOf(FILES);
    saveChanges();
    expect(await card().findByText(RELATIVE)).toBeTruthy();
    answer = { ...FILES, version: 4, warnings: [] };
    await changeOf(FILES);
    saveChanges();
    await waitFor(() => expect(screen.queryByRole('form')).toBeNull());
    expect(card().queryByText(RELATIVE)).toBeNull();
    answer = { ...FILES, version: 5 };
    await changeOf(FILES);
    saveChanges();
    await waitFor(() => expect(screen.queryByRole('form')).toBeNull());
    expect(card().queryByRole('list', { name: /Warnings/ })).toBeNull();
  });

  it('a taken name is said as shaked says it, and the form stays', async () => {
    show([], { [`POST ${L}`]: [409, { error: 'there is already a tool server named "github": choose another name' }] });
    fireEvent.click(await card().findByRole('button', { name: 'Add a server' }));
    type('Name', 'github');
    type('URL', 'https://api.example.com/mcp');
    fireEvent.click(form().getByRole('button', { name: 'Add server' }));
    expect((await form().findByRole('alert')).textContent).toMatch(/already a tool server named "github"/);
    expect(field('Name').value).toBe('github');
  });
});

const changeOf = async (s: ToolServer) => { fireEvent.click(await card().findByRole('button', { name: `Change ${s.name}` })); };
const saveChanges = () => fireEvent.click(form().getByRole('button', { name: 'Save changes' }));

describe('secrets', () => {
  it('a saved secret is never filled in: kept unless replaced or removed', async () => {
    const calls = show([GH], { [`PUT ${L}/g1`]: (b: unknown) => ({ ...GH, ...(b as object), version: 4 }) });
    await changeOf(GH);
    expect(form().getByText('saved')).toBeTruthy();
    expect(passwords()).toEqual([]);
    type('Name', 'gh');
    saveChanges();
    await waitFor(() => expect(sent(calls, 'PUT', `${L}/g1`)).toHaveLength(1));
    expect(sent(calls, 'PUT', `${L}/g1`)[0]).toEqual({ name: 'gh', transport: 'http', url: 'https://api.example.com/mcp', header: 'Authorization', version: 3 });
  });

  it('Replace asks for a new one; Remove sends an empty one', async () => {
    const calls = show([GH], { [`PUT ${L}/g1`]: GH });
    await changeOf(GH);
    fireEvent.click(form().getByRole('button', { name: 'Replace' }));
    expect(field('New secret').value).toBe('');
    type('New secret', 'Bearer new');
    saveChanges();
    await waitFor(() => expect(sent(calls, 'PUT', `${L}/g1`)[0]).toMatchObject({ secret: 'Bearer new', version: 3 }));
    await changeOf(GH);
    fireEvent.click(form().getByRole('button', { name: 'Remove' }));
    expect(form().getByText('The saved secret is removed when you save.')).toBeTruthy();
    saveChanges();
    await waitFor(() => expect(sent(calls, 'PUT', `${L}/g1`)[1]).toMatchObject({ secret: '' }));
  });

  it('a new URL says, before saving, that it removes the saved secret', async () => {
    const calls = show([GH], { [`PUT ${L}/g1`]: GH });
    await changeOf(GH);
    type('URL', 'https://other.example.com/mcp');
    expect(form().getByRole('status').textContent).toMatch(/A new URL removes the saved secret/);
    fireEvent.click(form().getByRole('button', { name: 'Replace' }));
    type('New secret', 'Bearer t');
    expect(form().queryByRole('status')).toBeNull();
    fireEvent.click(form().getByRole('button', { name: 'Keep the saved secret' }));
    saveChanges();
    await waitFor(() => expect(sent(calls, 'PUT', `${L}/g1`)[0]).not.toHaveProperty('secret'));
  });

  it('each saved variable is kept, replaced or removed on its own, its value never shown', async () => {
    const calls = show([FILES], { [`PUT ${L}/f1`]: FILES });
    await changeOf(FILES);
    expect(form().getByText('TOKEN')).toBeTruthy();
    expect(form().queryAllByLabelText('Variable name')).toEqual([]);
    expect(field('Value of TOKEN').value).toBe('');
    expect(field('Value of TOKEN').placeholder).toBe('Saved: kept unless you type a new value');
    fireEvent.change(field('Value of LEVEL'), { target: { value: 'debug' } });
    fireEvent.click(form().getByRole('button', { name: 'Add a variable' }));
    type('Variable name', 'MORE=1');
    saveChanges();
    await waitFor(() => expect(sent(calls, 'PUT', `${L}/f1`)[0]).toMatchObject({ env: { TOKEN: null, LEVEL: 'debug', MORE: '1' }, version: 2 }));
    await changeOf(FILES);
    fireEvent.click(form().getByRole('button', { name: 'Remove LEVEL' }));
    saveChanges();
    await waitFor(() => expect(sent(calls, 'PUT', `${L}/f1`)[1]).toMatchObject({ env: { TOKEN: null } }));
    await changeOf(FILES);
    fireEvent.click(form().getByRole('button', { name: 'Remove LEVEL' }));
    fireEvent.click(form().getByRole('button', { name: 'Remove TOKEN' }));
    saveChanges();
    await waitFor(() => expect(sent(calls, 'PUT', `${L}/f1`)[2]).toMatchObject({ env: {} }));
  });

  it('new arguments say, before saving, that they remove the saved values, and never send null', async () => {
    const calls = show([FILES], { [`PUT ${L}/f1`]: FILES });
    await changeOf(FILES);
    type('Arguments', '-y\nserver-fs\n/home/me/Other');
    expect(form().getByRole('status').textContent).toMatch(/remove all saved values \(TOKEN, LEVEL\)/);
    expect(field('Value of TOKEN').placeholder).toBe('Type it again, or it is removed');
    fireEvent.change(field('Value of TOKEN'), { target: { value: 't2' } });
    expect(form().getByRole('status').textContent).toMatch(/remove all saved values \(LEVEL\)/);
    saveChanges();
    await waitFor(() => expect(sent(calls, 'PUT', `${L}/f1`)[0]).toEqual({
      name: 'files', transport: 'stdio', command: 'npx', args: ['-y', 'server-fs', '/home/me/Other'], env: { TOKEN: 't2' }, version: 2,
    }));
  });
});

describe('a late save', () => {
  const NEWER = { ...GH, url: 'https://moved.example.com/mcp', version: 4 };

  it('never overwrites: the newer settings show beside yours until you pick', async () => {
    let reads = 0;
    const calls = show(() => ({ servers: [reads++ ? NEWER : GH] }), {
      [`PUT ${L}/g1`]: (b: unknown) => ((b as { version: number }).version === 3
        ? [409, { error: 'this server was changed meanwhile: load it again and make your change on that' }] : { ...NEWER, version: 5 }),
    });
    await changeOf(GH);
    type('Name', 'gh');
    saveChanges();
    expect((await form().findByRole('alert')).textContent).toMatch(/changed while you edited it, so nothing was saved/);
    expect(form().getByText('Saved meanwhile · version 4')).toBeTruthy();
    expect(within(form().getByLabelText('The newer settings')).getByText('https://moved.example.com/mcp')).toBeTruthy();
    expect(field('Name').value).toBe('gh');
    expect((form().getByRole('button', { name: 'Save changes' }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(form().getByRole('button', { name: 'Keep mine' }));
    // Against the newer settings, my URL is a new one: the saved secret would go.
    expect(form().getByRole('status').textContent).toMatch(/A new URL removes the saved secret/);
    saveChanges();
    await waitFor(() => expect(sent(calls, 'PUT', `${L}/g1`)).toHaveLength(2));
    expect(sent(calls, 'PUT', `${L}/g1`)[1]).toMatchObject({ name: 'gh', url: 'https://api.example.com/mcp', version: 4 });
  });

  it('the newer settings can be taken instead, which drops the draft', async () => {
    let reads = 0;
    show(() => ({ servers: [reads++ ? NEWER : GH] }), { [`PUT ${L}/g1`]: [409, { error: 'changed meanwhile' }] });
    await changeOf(GH);
    type('Name', 'gh');
    saveChanges();
    fireEvent.click(await form().findByRole('button', { name: 'Use the newer settings' }));
    expect(field('Name').value).toBe('github');
    expect(field('URL').value).toBe('https://moved.example.com/mcp');
    expect(onScreen()).not.toContain('Unsaved changes: yes');
  });

  it('a server deleted meanwhile can be added again from the draft', async () => {
    const calls = show([GH], { [`PUT ${L}/g1`]: [404, { error: 'there is no tool server g1' }], [`POST ${L}`]: GH });
    await changeOf(GH);
    saveChanges();
    fireEvent.click(await form().findByRole('button', { name: 'Add it as a new server' }));
    fireEvent.click(form().getByRole('button', { name: 'Add server' }));
    await waitFor(() => expect(sent(calls, 'POST')).toEqual([{ name: 'github', transport: 'http', url: 'https://api.example.com/mcp', header: 'Authorization' }]));
  });
});

describe('testing and deleting', () => {
  it('a test lists the tools as text and what was left out, or says why it failed', async () => {
    show([GH, FILES], {
      [`POST ${L}/g1/test`]: { ok: true, tools: [{ name: 'create_issue', description: '<b>Opens</b> an issue.' }], left_out: ['a tool named "X Y" was left out'] },
      [`POST ${L}/f1/test`]: { ok: false, error: 'files ended before it answered (exit status 1)' },
    });
    fireEvent.click(await card().findByRole('button', { name: 'Test github' }));
    expect(await card().findByText('Works: 1 tool')).toBeTruthy();
    expect(card().getByText('· <b>Opens</b> an issue.', { exact: false })).toBeTruthy();
    expect(document.querySelector('b')).toBeNull();
    expect(card().getByText('a tool named "X Y" was left out')).toBeTruthy();
    fireEvent.click(card().getByRole('button', { name: 'Test files' }));
    expect(await card().findByText('It didn’t work: files ended before it answered (exit status 1)')).toBeTruthy();
  });

  it('a delete asks first', async () => {
    const calls = show([GH], { [`DELETE ${L}/g1`]: { deleted: 'g1' } });
    fireEvent.click(await card().findByRole('button', { name: 'Delete github' }));
    const dialog = within(screen.getByRole('dialog', { name: 'Delete github?' }));
    expect(dialog.getByText(/Its saved secret is deleted with it/)).toBeTruthy();
    fireEvent.click(dialog.getByRole('button', { name: 'Cancel' }));
    expect(sent(calls, 'DELETE', `${L}/g1`)).toEqual([]);
    fireEvent.click(card().getByRole('button', { name: 'Delete github' }));
    fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Delete server' }));
    await waitFor(() => expect(calls.some((c) => c.method === 'DELETE' && c.path === `${L}/g1`)).toBe(true));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  });
});

describe('the draft', () => {
  it('arguments are lines, never split on spaces; NAME=value splits at the first =', () => {
    expect(parseArgs(' -y \n\n/a b/c\r\n')).toEqual(['-y', '/a b/c']);
    expect(splitPair('A=b=c')).toEqual({ name: 'A', value: 'b=c' });
    expect(splitPair('PLAIN')).toBeNull();
    expect(commandLine('npx', ['-y', "it's", 'a b'])).toBe(`npx -y 'it'\\''s' 'a b'`);
  });

  it('sends only its transport’s fields, and keeps, replaces or removes each variable', () => {
    const e = editing(FILES);
    const [token, level] = e.draft.env;
    const withEnv = (env: EnvRow[], args = FILES.args.join('\n')) => bodyOf({ ...e, draft: { ...e.draft, env, args } });
    expect(bodyOf(e)).toEqual({ name: 'files', transport: 'stdio', command: 'npx', args: FILES.args, version: 2 });
    expect(withEnv([]).env).toEqual({});
    expect(withEnv([token]).env).toEqual({ TOKEN: null });
    expect(withEnv([token, { ...level, value: 'v' }]).env).toEqual({ TOKEN: null, LEVEL: 'v' });
    // Another program keeps no saved value: those without a new one are left out, never null.
    expect(withEnv([token, { ...level, value: 'v' }], '-y').env).toEqual({ LEVEL: 'v' });
    expect(withEnv([token, level], '-y').env).toEqual({});
    // A new server has nothing saved to keep.
    expect(bodyOf(asNew(e)).env).toBeUndefined();
    const http = { ...e, draft: { ...e.draft, transport: 'http' as const, url: 'https://x.example' } };
    expect(bodyOf(http)).toEqual({ name: 'files', transport: 'http', url: 'https://x.example', version: 2 });
    expect(clearedBySave(http)).toMatch(/removes the saved variables \(TOKEN, LEVEL\)/);
    expect(clearedBySave(editing(GH))).toBeNull();
  });

  it('a refusal is late only when the server is newer', () => {
    const e = editing(GH);
    expect(refusedFor(e, undefined)).toBe('gone');
    expect(refusedFor(e, GH)).toBeNull();
    const late = refusedFor({ ...e, draft: { ...e.draft, name: 'gh' } }, { ...GH, version: 4 });
    expect(late).toMatchObject({ newer: { version: 4 } });
    if (late === 'gone' || late === null) throw new Error('late');
    expect(keepMine(late)).toMatchObject({ base: { version: 4 }, draft: { name: 'gh' }, newer: null });
    expect(takeNewer(late)).toMatchObject({ base: { version: 4 }, draft: { name: 'github' }, newer: null });
  });
});
