// @vitest-environment jsdom
// Using the page: the app's own Radix and React components, driven as a person's hand would, and
// every check that stops a step that isn't safe any more.
import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { Button } from '@/components/ui/button';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Toggle } from '@/components/ui/toggle';
import { reportOnScreen } from '@/hooks/useOnScreen';
import type { Step, StepDo, UiResult } from '@/model/assistant';
import { ScreenWatch } from '../screen/ScreenWatch';
import { LOCKED, MAX_STEPS, STOPPED, UNWARNED } from './act';
import { look } from './look';
import { perform } from './perform';
import { forgetChanges, unsaved, watchChanges } from './unsaved';
import { setPlace } from './where';

class NoResize { observe() {} disconnect() {} unobserve() {} }
globalThis.ResizeObserver ??= NoResize as unknown as typeof ResizeObserver;

let stopWatching: () => void;
beforeEach(() => { setPlace('/runs', ''); stopWatching = watchChanges(); });
afterEach(() => { stopWatching(); forgetChanges(); reportOnScreen('draft', null); cleanup(); });

function Page() {
  const [tab, setTab] = useState('world');
  const [name, setName] = useState('');
  const [model, setModel] = useState('a');
  const [rows, setRows] = useState(['Refund 27', 'Refund 28']);
  const [deleted, setDeleted] = useState('');
  return (
    <>
      <Tabs value={tab} onValueChange={setTab}>
        <TabsList><TabsTrigger value="world">World</TabsTrigger><TabsTrigger value="log">Log</TabsTrigger></TabsList>
        <TabsContent value="world">World view</TabsContent><TabsContent value="log">Log view</TabsContent>
      </Tabs>
      <Input aria-label="Name" value={name} onChange={(e) => setName(e.target.value)} /><p>Name is {name}</p>
      <select aria-label="Model" value={model} onChange={(e) => setModel(e.target.value)}><option value="a">Alpha</option><option value="b">Beta</option></select>
      <p>Model is {model}</p>
      <DropdownMenu>
        <DropdownMenuTrigger asChild><Button>More</Button></DropdownMenuTrigger>
        <DropdownMenuContent><DropdownMenuItem onSelect={() => setDeleted('yes')}>Delete all</DropdownMenuItem></DropdownMenuContent>
      </DropdownMenu>
      <p>Deleted: {deleted}</p>
      <ul>{rows.map((r, i) => <li key={i}>{r} <Button onClick={() => setRows((l) => l.filter((_, j) => j !== i))}>Remove</Button></li>)}</ul>
      <Button disabled>Deploy</Button>
    </>
  );
}

const control = (name: string, at = 0) => look().controls.filter((c) => c.name === name)[at];
const step = (what: StepDo, name: string, value?: string, at = 0): Step => ({ do: what, value, control: control(name, at) });

async function run(steps: Step[], { agreed = false, warned = false, stop = new AbortController() } = {}): Promise<UiResult> {
  let result: UiResult = {};
  // Planned on the page as it is: the look's path, as shaked sends it back.
  const path = look().path;
  await act(async () => { result = await perform({ act: { steps, path } }, { agreed, warned, shared: true, signal: stop.signal }); });
  return result;
}

describe('the app’s own components', () => {
  it('a tab opens on the pointer, as Radix needs, without a yes', async () => {
    render(<Page />);
    const r = await run([step('click', 'Log')]);
    expect(r.error).toBeUndefined();
    expect(r).toMatchObject({ done: 1 });
    expect(screen.getByText('Log view')).toBeTruthy();
    expect(r.look?.lines).toContain('Log view');
  });
  it('arrow keys move between tabs', async () => {
    render(<Page />);
    expect(await run([step('press', 'World', 'ArrowRight')], { agreed: true })).toMatchObject({ done: 1 });
    await waitFor(() => expect(screen.getByText('Log view')).toBeTruthy());
  });
  it('a controlled field and a list hear what is typed and chosen', async () => {
    render(<Page />);
    expect(await run([step('fill', 'Name', 'Order desk'), step('choose', 'Model', 'Beta')], { agreed: true })).toMatchObject({ done: 2 });
    expect(screen.getByText('Name is Order desk')).toBeTruthy();
    expect(screen.getByText('Model is b')).toBeTruthy();
  });
  it('a menu opens freely; its item waits for a yes, and runs once with one', async () => {
    render(<Page />);
    expect(await run([step('click', 'More')])).toMatchObject({ done: 1 });
    const refused = await run([step('click', 'Delete all')]);
    expect(refused.done).toBe(0);
    expect(refused.error).toMatch(/needs the person’s yes/);
    expect(refused.tried).toBe(false);
    expect(screen.getByText('Deleted:').textContent).toBe('Deleted: ');
    expect(await run([step('click', 'Delete all')], { agreed: true })).toMatchObject({ done: 1 });
    expect(screen.getByText('Deleted: yes')).toBeTruthy();
  });
});

describe('a step that isn’t safe any more stops the call', () => {
  it('when its row moved: the list that moved up never gets the wrong row changed', async () => {
    render(<Page />);
    const steps = [step('click', 'Remove', undefined, 0), step('click', 'Remove', undefined, 1)];
    const r = await run(steps, { agreed: true });
    expect(r.done).toBe(1);
    expect(r.error).toMatch(/no longer on the page/);
    expect(screen.getByText(/Refund 28/)).toBeTruthy();
    // The same element now shows another row: its first button is not "Remove" in "Refund 27" any more.
    expect((await run([steps[0]], { agreed: true })).error).toMatch(/changed: it is now button "Remove" in “Refund 28 Remove”/);
  });
  it('when it is disabled, gone, hidden, or holds another value', async () => {
    render(<Page />);
    expect((await run([step('click', 'Deploy')], { agreed: true })).error).toMatch(/disabled/);
    const name = step('click', 'Name');
    await run([step('fill', 'Name', 'x')], { agreed: true });
    expect((await run([name], { agreed: true })).error).toMatch(/now holds "x"/);
    const log = step('click', 'Log view');
    expect(log.control).toBeUndefined();
    const world = step('click', 'World');
    const tab = screen.getByRole('tab', { name: 'World' });
    tab.hidden = true;
    expect((await run([world])).error).toMatch(/hidden/);
    tab.hidden = false;
    act(() => { tab.textContent = 'Planet'; });
    expect((await run([world])).error).toMatch(/changed: it is now tab "Planet"/);
  });
  it('when it is gone', async () => {
    render(<Page />);
    const second = step('click', 'Remove', undefined, 1);
    await run([step('click', 'Remove', undefined, 1)], { agreed: true });
    expect((await run([second], { agreed: true })).error).toMatch(/no longer on the page/);
  });
  it('an empty value may come as null', async () => {
    render(<Page />);
    const tab = step('click', 'Log');
    expect(await run([{ ...tab, control: { ...tab.control, value: null as unknown as string } }])).toMatchObject({ done: 1 });
  });
  it('a value an earlier step set is expected', async () => {
    render(<Page />);
    const r = await run([step('fill', 'Name', 'a'), step('fill', 'Name', 'b')], { agreed: true });
    expect(r).toMatchObject({ done: 2 });
    expect(screen.getByText('Name is b')).toBeTruthy();
  });
  it('when the request was withdrawn', async () => {
    render(<Page />);
    const stop = new AbortController();
    stop.abort();
    expect(await run([step('click', 'Log')], { stop })).toMatchObject({ done: 0, error: STOPPED, tried: false });
  });
  it('on pages that hold keys or its own permissions, even after a yes', async () => {
    render(<Page />);
    const steps = [step('click', 'Log')];
    for (const path of ['/settings/project', '/get-started', '/connect']) {
      setPlace(path, '');
      expect(await run(steps, { agreed: true, warned: true })).toMatchObject({ done: 0, error: LOCKED, tried: false });
    }
  });
  it('keys other than the few it may press, and too many steps', async () => {
    render(<Page />);
    expect((await run([step('press', 'Name', 'Tab')], { agreed: true })).error).toMatch(/can press only Enter/);
    expect((await run(Array.from({ length: MAX_STEPS + 1 }, () => step('click', 'Log')))).error).toMatch(/At most 10/);
  });
});

describe('what the person saw is what is done', () => {
  it('nothing behind a dialog that opened since the look', async () => {
    render(<Page />);
    const tab = step('click', 'Log');
    const dialog = Object.assign(document.createElement('div'), { role: 'dialog', innerHTML: '<p>Discard your changes?</p>' });
    dialog.setAttribute('role', 'dialog');
    dialog.setAttribute('aria-modal', 'true');
    document.body.append(dialog);
    expect((await run([tab])).error).toMatch(/behind an open dialog/);
    dialog.remove();
  });
  it('nothing typed into a field the person can’t type into', async () => {
    render(<><Page /><input aria-label="Id" readOnly defaultValue="mill" /><input aria-label="Ref" aria-readonly="true" defaultValue="x" /></>);
    expect((await run([step('fill', 'Id', 'other')], { agreed: true })).error).toMatch(/read-only/);
    expect((await run([step('fill', 'Ref', 'other')], { agreed: true })).error).toMatch(/read-only/);
    expect(screen.getByLabelText<HTMLInputElement>('Id').value).toBe('mill');
  });
  it('an option is chosen by the words it shows, and only when they name one', async () => {
    render(<><Page /><select aria-label="Twice"><option value="1">Same</option><option value="2">Same</option></select></>);
    // It broke while it was done, so it isn't said that nothing happened.
    const broke = await run([step('choose', 'Model', 'b')], { agreed: true });
    expect(broke.error).toMatch(/no option "b"/);
    expect(broke).toMatchObject({ done: 0, tried: true });
    expect((await run([step('choose', 'Twice', 'Same')], { agreed: true })).error).toMatch(/2 options read "Same"/);
    expect(screen.getByText('Model is a')).toBeTruthy();
  });
  it('no click on something another element covers', async () => {
    render(<Page />);
    const cover = document.createElement('div');
    document.body.append(cover);
    const was = document.elementFromPoint;
    document.elementFromPoint = () => cover;
    try {
      expect((await run([step('click', 'Log')])).error).toMatch(/covers it/);
    } finally {
      document.elementFromPoint = was;
      cover.remove();
    }
    expect(screen.getByText('World view')).toBeTruthy();
  });
});

describe('on or off is part of what the person agreed to', () => {
  function Switches() {
    const [on, setOn] = useState(false);
    return <><Toggle checked={on} onChange={setOn} label="Paired seeds" /><p>Seeds {on ? 'on' : 'off'}</p></>;
  }
  it('a click stops if the switch was turned since the look', async () => {
    render(<Switches />);
    const click = step('click', 'Paired seeds');
    expect(click.control.value).toBe('off');
    act(() => screen.getByRole('switch').click());
    expect((await run([click], { agreed: true })).error).toMatch(/now holds "on"/);
    expect(screen.getByText('Seeds on')).toBeTruthy();
  });
  it('a click that turns it is what the next step expects', async () => {
    render(<Switches />);
    const click = step('click', 'Paired seeds');
    expect(await run([click, click, click], { agreed: true })).toMatchObject({ done: 3 });
    expect(screen.getByText('Seeds on')).toBeTruthy();
  });
});

describe('unsaved work', () => {
  it('every step asks, and none runs unless the card warned', async () => {
    render(<Page />);
    act(() => reportOnScreen('draft', 'Unsaved changes: yes'));
    const tab = [step('click', 'Log')];
    expect(await run(tab, { agreed: true })).toMatchObject({ done: 0, error: UNWARNED, tried: false });
    expect((await run(tab, { warned: true })).error).toMatch(/needs the person’s yes/);
    expect(await run(tab, { agreed: true, warned: true })).toMatchObject({ done: 1 });
  });
  it('is what the person typed, never what the assistant typed', async () => {
    render(<Page />);
    await run([step('fill', 'Name', 'mine?')], { agreed: true });
    expect(unsaved()).toBe(false);
    screen.getByLabelText('Name').dispatchEvent(new Event('input', { bubbles: true }));
    expect(unsaved()).toBe(true);
    forgetChanges();
    expect(unsaved()).toBe(false);
  });
  it('a search field is not work to lose, and a closed dialog took its draft with it', () => {
    document.body.innerHTML = '<input type="search" id="s"><div role="dialog" id="d"><input id="f"></div>';
    document.getElementById('s')!.dispatchEvent(new Event('input', { bubbles: true }));
    expect(unsaved()).toBe(false);
    document.getElementById('f')!.dispatchEvent(new Event('input', { bubbles: true }));
    expect(unsaved()).toBe(true);
    document.getElementById('d')!.remove();
    expect(unsaved()).toBe(false);
  });
});

describe('what the assistant does is not what the person did', () => {
  it('its clicks are not in what the person just did', async () => {
    const watch = new ScreenWatch();
    watch.moved('/runs', '');
    const stop = watch.start();
    render(<Page />);
    await run([step('click', 'Log')]);
    screen.getByRole('tab', { name: 'World' }).click();
    stop();
    expect(watch.read(true).recent).toEqual(['opened /runs', 'clicked "World"']);
  });
});
