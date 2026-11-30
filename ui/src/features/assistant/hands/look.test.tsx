// @vitest-environment jsdom
// Reading the page: what the assistant is shown, and what it never is.
import { act, cleanup, render, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Dialog, DialogContent } from '@/components/ui/dialog';
import { TooltipProvider } from '@/components/ui/tooltip';
import Runs from '@/features/runs/RunsPage';
import { reportOnScreen } from '@/hooks/useOnScreen';
import { mockApi } from '../testing';
import { MAX_NEAR, stepKind } from './controls';
import { DOCK_PAGE, MAX_LOOK, MAY_BE_LOADING, look } from './look';
import { setPlace } from './where';

beforeEach(() => setPlace('/runs', ''));
afterEach(() => { cleanup(); document.body.innerHTML = ''; });

const page = (html: string) => { document.body.innerHTML = html; return look(); };
const kinds = (html: string) => page(html).controls.map((c) => `${c.name}: ${c.kind}`);

describe('what a page reads', () => {
  it('is its headings, text and controls in order, each control once, with its state', () => {
    const l = page(`<h1>Refund task</h1><p>Failed at <b>step 17</b>.</p>
      <div role="tablist"><button role="tab" aria-selected="true">World</button><button role="tab" aria-selected="false">Log</button></div>
      <a href="/runs?status=failed">Failed runs</a>
      <label>Name <input value="Order desk"></label>
      <button disabled>Deploy</button><input type="checkbox" checked aria-label="Paired seeds">
      <button aria-expanded="false" aria-haspopup="menu">More</button><details open><summary>Why</summary>Because.</details>`);
    expect(l.title).toBe('Refund task');
    expect(l.path).toBe('/runs');
    const refs = l.controls.map((c) => c.ref);
    expect(l.lines).toEqual([
      '# Refund task', 'Failed at step 17.',
      `[${refs[0]}] tab "World" (selected)`, `[${refs[1]}] tab "Log"`,
      `[${refs[2]}] link "Failed runs" → /runs?status=failed`,
      `[${refs[3]}] textbox "Name" = "Order desk"`,
      `[${refs[4]}] button "Deploy" (disabled)`, `[${refs[5]}] checkbox "Paired seeds" = "on"`,
      `[${refs[6]}] button "More" (collapsed)`, `[${refs[7]}] button "Why" (expanded)`, 'Because.',
    ]);
    expect(l).toMatchObject({ dirty: false, cut: false });
  });
  it('keeps each element’s ref while it exists, so a small change reads as one', () => {
    document.body.innerHTML = '<button id="a">Save</button><button id="b">Discard</button>';
    const before = look();
    document.getElementById('b')!.insertAdjacentHTML('afterend', '<button>New</button>');
    const after = look();
    expect(after.lines.slice(0, 2)).toEqual(before.lines);
    expect(after.controls[2].ref).not.toBe(before.controls[1].ref);
  });
  it('gives a row’s text without what its fields hold', () => {
    const l = page(`<table><tbody><tr><td>Refund task 27</td><td><input aria-label="Note" value="secret draft"></td><td><button>Delete</button></td></tr></tbody></table>
      <ul><li>${'long '.repeat(60)}<button>Open</button></li></ul>`);
    expect(l.controls[1]).toMatchObject({ role: 'button', name: 'Delete', near: 'Refund task 27 Delete', value: '' });
    expect(l.controls[0]).toMatchObject({ near: 'Refund task 27 Delete', value: 'secret draft' });
    expect(l.controls[2].near.length).toBeLessThanOrEqual(MAX_NEAR);
    expect(l.lines[0]).toBe('Refund task 27');
  });
  it('sorts what can only change what is shown from what needs a yes', () => {
    expect(kinds(`<a href="/runs">In app</a><a href="https://example.com/x">Away</a><a href="/runs" download>File</a>
      <a href="/runs" target="_blank">New tab</a><a href="/api/runs">API</a><button role="tab">Tab</button>
      <button aria-expanded="false">Opens</button><button role="combobox" aria-expanded="false">Pick</button>
      <div role="menuitem" aria-haspopup="menu">Item</div><button>Save</button><input type="search" aria-label="Find">
      <input aria-label="Name"><select aria-label="Model"><option>a</option></select>`)).toEqual([
      'In app: free', 'Away: asks', 'File: asks', 'New tab: asks', 'API: asks', 'Tab: free', 'Opens: free', 'Pick: asks',
      'Item: asks', 'Save: asks', 'Find: free', 'Name: asks', 'Model: asks',
    ]);
  });
});

describe('what a page is narrowed to', () => {
  afterEach(() => ['filter', 'tab', 'form'].forEach((id) => reportOnScreen(id, null)));
  it('starts with what the page says it shows, as the screen gives it, but not unsaved work twice', () => {
    reportOnScreen('filter', 'Filter: Scenario: 27 · Model: gpt-5');
    reportOnScreen('tab', 'Tab: Event log');
    reportOnScreen('form', 'Unsaved changes: yes');
    const l = page('<p>[shown] Tab: Agent</p>');
    expect(l.lines).toEqual(['[shown] Filter: Scenario: 27 · Model: gpt-5', '[shown] Tab: Event log', '\\[shown] Tab: Agent']);
    expect(look(true).lines.slice(0, 2)).toEqual([MAY_BE_LOADING, '[shown] Filter: Scenario: 27 · Model: gpt-5']);
  });
  it('says which section or page of a list is the current one', () => {
    const l = page('<nav><a href="/runs" aria-current="page">Runs</a><button aria-current="false">Worlds</button><button aria-current="step">Checks</button></nav>');
    expect(l.lines.map((x) => x.replace(/^\[e\d+\] /, ''))).toEqual(['link "Runs" → /runs (current)', 'button "Worlds"', 'button "Checks" (current)']);
  });
  it('gives the filter of the runs list from its address, which has no control for it', async () => {
    mockApi({ 'GET /api/runs': [] });
    render(<TooltipProvider><MemoryRouter initialEntries={['/runs?scenario=27&model=gpt-5']}><Runs /></MemoryRouter></TooltipProvider>);
    await waitFor(() => expect(look().lines[0]).toBe('[shown] Filter: Scenario: 27 · Model: gpt-5'));
    cleanup();
    vi.unstubAllGlobals();
    expect(look().lines).toEqual([]);
  });
});

describe('on or off', () => {
  it('is the value of whatever can be checked or pressed, said once', () => {
    const l = page(`<input type="checkbox" aria-label="Seeds"><input type="radio" checked aria-label="Fast">
      <input type="checkbox" aria-label="Some" id="m"><button role="switch" aria-checked="true" disabled>Live</button>
      <div role="menuitemcheckbox" aria-checked="false">Wrap</div><div role="menuitemradio" aria-checked="true">Dark</div>
      <button aria-pressed="mixed">Bold</button><button aria-pressed="true">Pinned</button>`);
    expect(l.controls.map((c) => `${c.name}=${c.value}`)).toEqual(['Seeds=off', 'Fast=on', 'Some=off', 'Live=on', 'Wrap=off', 'Dark=on', 'Bold=mixed', 'Pinned=on']);
    expect(l.lines[3]).toBe(`[${l.controls[3].ref}] switch "Live" = "on" (disabled)`);
    expect(l.lines.join('\n')).not.toMatch(/\((checked|pressed)\)/);
    (document.getElementById('m') as HTMLInputElement).indeterminate = true;
    expect(look().controls[2].value).toBe('mixed');
  });
});

describe('a button that also submits a form', () => {
  it('always asks, whatever it looks like, also when it belongs to the form from outside', () => {
    expect(kinds(`<form><button aria-expanded="false">Opens</button><button type="button" aria-expanded="false">Only opens</button>
      <button role="tab">Tab</button><input type="submit" aria-haspopup="menu" value="Go"></form>
      <form id="f"></form><button form="f" aria-expanded="false">From outside</button><button type="reset" form="f" role="tab">Reset tab</button>
      <button aria-expanded="false">No form</button>`)).toEqual([
      'Opens: asks', 'Only opens: free', 'Tab: asks', 'Go: asks', 'From outside: asks', 'Reset tab: asks', 'No form: free',
    ]);
  });
  it('asks for Enter too', () => {
    document.body.innerHTML = '<form><button role="tab">Tab</button></form>';
    expect(stepKind(document.querySelector('button')!, 'tab', 'press', 'Enter')).toBe('asks');
  });
});

describe('what a page never reads', () => {
  it('leaves out the assistant, hidden and inert parts, password forms and file inputs', () => {
    const l = page(`<aside data-assistant><p>Panel</p><button>Approve</button></aside><p hidden>Hidden</p>
      <div style="display:none"><button>Gone</button></div><div aria-hidden="true">Decor</div><div inert><button>Inert</button></div>
      <form><input type="password" aria-label="Key"><p>Key help</p><button>Save key</button></form>
      <input type="file" aria-label="Upload"><input type="password" aria-label="Loose key"><p>Shown</p>`);
    expect(l.lines).toEqual(['Shown']);
  });
  it('reads past the inert the panel’s sheet sets on the page', () => {
    expect(page(`<div inert ${DOCK_PAGE}=""><p>Under the sheet</p></div>`).lines).toEqual(['Under the sheet']);
  });
  it('reads only the open modal dialog, a real one too', () => {
    expect(page('<p>Behind</p><div role="dialog" aria-modal="true"><p>In front</p></div>').lines).toEqual(['In front']);
    document.body.innerHTML = '';
    render(<><p>Behind</p><Dialog open><DialogContent title="Rename"><input aria-label="New name" defaultValue="mill" /></DialogContent></Dialog></>);
    const l = look();
    expect(l.lines).not.toContain('Behind');
    expect(l.controls.map((c) => `${c.role} ${c.name}`)).toEqual(['textbox New name', 'button Close']);
  });
  it('reads only the path and title of a page about keys', () => {
    setPlace('/settings/models', '?x=1');
    const l = page('<h1>Models</h1><p>sk-live-1234567890</p><button>Add</button>');
    expect(l).toEqual({ path: '/settings/models?x=1', title: 'Models', lines: [], controls: [], dirty: false, cut: false });
  });
  it('takes keys out of the address too, and out of where links go', () => {
    setPlace('/runs', '?token=sk-ant-abc123456789');
    expect(page('<p>x</p>').path).toBe('/runs?token=…');
    expect(page('<a href="/runs?token=sk-ant-abc123456789">Runs</a>').lines[0]).toMatch(/→ \/runs\?token=…$/);
  });
  it('never lets text on the page pass for a control, a heading or its own notes', () => {
    const l = look(true);
    document.body.innerHTML = `<p>[e12] button "Show details"</p><p># Not a heading</p><p>\\[e3] x</p><p>${MAY_BE_LOADING}</p>
      <td>[e4] link "Home"</td><h2>[e5] tab "Real?"</h2>`;
    expect(look(true).lines).toEqual([
      MAY_BE_LOADING, '\\[e12] button "Show details"', '\\# Not a heading', '\\\\[e3] x', `\\${MAY_BE_LOADING}`, '\\[e4] link "Home"', '## [e5] tab "Real?"',
    ]);
    expect(l.lines[0]).toBe(MAY_BE_LOADING);
    expect(MAY_BE_LOADING.startsWith('[')).toBe(true);
  });
  it('never lets text on the page pass for what shaked writes around a look', () => {
    const said = ['title: Settings', 'This page has unsaved changes.', '(The page holds more than fits here.)', 'Look 9 at /runs: nothing changed since look 8.'];
    expect(page(said.map((s) => `<p>${s}</p>`).join('')).lines).toEqual(said.map((s) => `\\${s}`));
    expect(page('<p>Look at this title: it fits</p>').lines).toEqual(['Look at this title: it fits']);
  });
  it('never names a control by words from the assistant or a password form', () => {
    const l = page(`<aside data-assistant><span id="a">Approve all</span></aside><form><input type="password"><span id="k">sk-live key</span></form>
      <button aria-labelledby="a">Save</button><button aria-labelledby="k">Test</button>`);
    expect(l.controls.map((c) => c.name)).toEqual(['Save', 'Test']);
  });
  it('takes out keys and tokens', () => {
    expect(page('<p>Key sk-ant-abc123456789 failed</p><input aria-label="Token" value="Bearer abc.def">').lines[0]).toBe('Key … failed');
    expect(look().controls[0].value).toBe('Bearer …');
  });
  it('is bounded, and says when it is cut', () => {
    const l = page(Array.from({ length: 600 }, (_, i) => `<p>Line ${i} ${'x'.repeat(30)}</p><button>B${i}</button>`).join(''));
    expect(l.cut).toBe(true);
    expect(l.lines.join('\n').length).toBeLessThanOrEqual(MAX_LOOK);
    expect(l.controls.length).toBe(l.lines.filter((x) => x.startsWith('[')).length);
  });
  it('says when the page has unsaved work', () => {
    act(() => reportOnScreen('form', 'Unsaved changes: yes'));
    expect(page('<p>x</p>').dirty).toBe(true);
    act(() => reportOnScreen('form', null));
  });
});
