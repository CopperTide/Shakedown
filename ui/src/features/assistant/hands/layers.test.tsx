// @vitest-environment jsdom
// Approving beside an open dialog, menu or popover of the app: with the mouse and the keyboard, and
// the layer stays open with what was typed in it.
import { act, cleanup, render, screen } from '@testing-library/react';
import { PointerEventsCheckLevel, userEvent } from '@testing-library/user-event';
import { type ReactNode, useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent } from '@/components/ui/dialog';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Hint } from '@/components/ui/hint';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Tooltip, TooltipProvider } from '@/components/ui/tooltip';
import { SurfaceContext } from '@/lib/surface';
import { SURFACE } from '../surface';
import { guardLayers } from './layers';

class NoResize { observe() {} disconnect() {} unobserve() {} }
globalThis.ResizeObserver ??= NoResize as unknown as typeof ResizeObserver;

let unguard: () => void;
const approved = vi.fn();
beforeEach(() => { unguard = guardLayers(); approved.mockReset(); });
afterEach(() => { unguard(); cleanup(); document.body.innerHTML = ''; });

// jsdom has no style sheet: the page's rule that keeps the assistant usable beside a modal layer is index.css's.
const user = () => userEvent.setup({ pointerEventsCheck: PointerEventsCheckLevel.Never });

function Panel() {
  return (
    <aside {...SURFACE}>
      <button type="button" onClick={approved}>Approve</button>
      <div data-testid="log">Conversation</div>
    </aside>
  );
}

function RenameDialog() {
  const [open, setOpen] = useState(true);
  return <Dialog open={open} onOpenChange={setOpen}><DialogContent title="Rename"><Input aria-label="New name" /></DialogContent></Dialog>;
}

function MenuOnPage() {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild><Button>More</Button></DropdownMenuTrigger>
      <DropdownMenuContent><DropdownMenuItem>Delete all</DropdownMenuItem></DropdownMenuContent>
    </DropdownMenu>
  );
}

function PopoverOnPage() {
  return <Popover><PopoverTrigger>Filter</PopoverTrigger><PopoverContent><Input aria-label="Status" /></PopoverContent></Popover>;
}

const show = (layer: ReactNode) => render(<>{layer}<Panel /></>);
const approve = () => screen.getByRole('button', { name: 'Approve', hidden: true });

describe('an open dialog of the app', () => {
  it('stays open, with what was typed, when the person approves with the mouse', async () => {
    const u = user();
    show(<RenameDialog />);
    await u.type(screen.getByLabelText('New name'), 'mill-2');
    await u.click(approve());
    expect(approved).toHaveBeenCalledOnce();
    expect(screen.getByRole('dialog')).toBeTruthy();
    expect(screen.getByLabelText<HTMLInputElement>('New name').value).toBe('mill-2');
  });
  it('lets the keyboard reach Approve, and stays open', async () => {
    const u = user();
    show(<RenameDialog />);
    await u.type(screen.getByLabelText('New name'), 'x');
    act(() => approve().focus());
    expect(document.activeElement).toBe(approve());
    await u.keyboard(' ');
    expect(approved).toHaveBeenCalledOnce();
    await u.keyboard('{Escape}');
    expect(screen.getByRole('dialog')).toBeTruthy();
    expect(screen.getByLabelText<HTMLInputElement>('New name').value).toBe('x');
  });
  it('still closes on a press outside it that isn’t the assistant', async () => {
    const u = user();
    render(<><RenameDialog /><p>Page</p></>);
    await u.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});

describe('the guard at the body', () => {
  const fire = (target: Element, event: Event) => { target.dispatchEvent(event); };
  const focus = (type: 'focusin' | 'focusout', relatedTarget: Element | null) => new FocusEvent(type, { bubbles: true, relatedTarget });
  it('keeps the page’s layers from hearing focus and scrolling that cross to the assistant, and only those', () => {
    document.body.innerHTML = '<input id="page"><input id="page2"><aside data-assistant><button id="own">Approve</button><button id="own2">No</button></aside>';
    const [page, page2, own, own2] = ['page', 'page2', 'own', 'own2'].map((id) => document.getElementById(id)!);
    const heard: string[] = [];
    const hear = (e: Event) => heard.push(`${e.type} ${(e.target as Element).id}`);
    const kinds = ['focusin', 'focusout', 'wheel', 'touchstart', 'touchmove'];
    kinds.forEach((k) => document.addEventListener(k, hear));
    fire(own, focus('focusin', page));
    fire(page, focus('focusout', own));
    fire(own, focus('focusin', null));
    fire(own, new WheelEvent('wheel', { bubbles: true }));
    fire(own, new Event('touchmove', { bubbles: true }));
    expect(heard).toEqual([]);
    fire(page2, focus('focusin', page));
    fire(own2, focus('focusin', own));
    fire(own, focus('focusout', page));
    fire(page, new WheelEvent('wheel', { bubbles: true }));
    expect(heard).toEqual(['focusin page2', 'focusin own2', 'focusout own', 'wheel page']);
    kinds.forEach((k) => document.removeEventListener(k, hear));
  });
  it('lets the assistant scroll beside an open dialog, which stops the page from scrolling', () => {
    show(<RenameDialog />);
    const onPanel = new WheelEvent('wheel', { bubbles: true, cancelable: true, deltaY: 40 });
    screen.getByTestId('log').dispatchEvent(onPanel);
    expect(onPanel.defaultPrevented).toBe(false);
    const behind = document.createElement('p');
    document.body.append(behind);
    const onPage = new WheelEvent('wheel', { bubbles: true, cancelable: true, deltaY: 40 });
    behind.dispatchEvent(onPage);
    expect(onPage.defaultPrevented).toBe(true);
    behind.remove();
  });
});

describe('what opens inside the assistant', () => {
  function Opened({ inside }: { inside: boolean }) {
    const all = (
      <TooltipProvider delayDuration={0}>
        <Hint hint="What it may do">Assistant</Hint>
        <Tooltip content="Older chats"><button type="button">History</button></Tooltip>
        <PopoverOnPage /><MenuOnPage /><RenameDialog />
      </TooltipProvider>
    );
    return inside ? <SurfaceContext value>{all}</SurfaceContext> : all;
  }
  /** Opens each layer in turn; `marked` tells, while it is open, whether it is on the assistant's surface. */
  const opened = async (inside: boolean) => {
    const u = user();
    const marked: boolean[] = [];
    const mark = (el: Element) => marked.push(el.closest('[data-assistant]') !== null);
    render(<Opened inside={inside} />);
    mark(screen.getByRole('dialog', { name: 'Rename' }));
    await u.keyboard('{Escape}');
    await u.hover(screen.getByText('Assistant'));
    mark(await screen.findByText('What it may do'));
    await u.hover(screen.getByText('History'));
    mark((await screen.findAllByText('Older chats'))[0]);
    await u.click(screen.getByText('Filter'));
    mark(screen.getByLabelText('Status'));
    await u.click(screen.getByRole('button', { name: 'More' }));
    mark(screen.getByRole('menuitem', { name: 'Delete all' }));
    return marked;
  };
  it('is on the assistant’s surface without each caller saying so', async () => {
    expect(await opened(true)).toEqual([true, true, true, true, true]);
  });
  it('and what opens on the page is not', async () => {
    expect(await opened(false)).toEqual([false, false, false, false, false]);
  });
});

describe('an open menu or popover of the app', () => {
  it('a menu stays open when the person approves', async () => {
    const u = user();
    show(<MenuOnPage />);
    await u.click(screen.getByRole('button', { name: 'More' }));
    expect(screen.getByRole('menuitem', { name: 'Delete all' })).toBeTruthy();
    await u.click(approve());
    act(() => approve().focus());
    expect(approved).toHaveBeenCalledOnce();
    expect(screen.getByRole('menuitem', { name: 'Delete all' })).toBeTruthy();
  });
  it('a popover stays open, and so does what was typed in it', async () => {
    const u = user();
    show(<PopoverOnPage />);
    await u.click(screen.getByText('Filter'));
    await u.type(screen.getByLabelText('Status'), 'failed');
    await u.click(approve());
    expect(approved).toHaveBeenCalledOnce();
    expect(screen.getByLabelText<HTMLInputElement>('Status').value).toBe('failed');
  });
});
