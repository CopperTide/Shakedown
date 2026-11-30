// What the person sees while the assistant uses the page: a bar that says so, with Stop; a short
// highlight on the control it uses; and its note, anchored to what it points at. All of it is the
// assistant's surface: never read or used by it, never counted as the person's.
import { MousePointerClick } from 'lucide-react';
import { type KeyboardEvent, useEffect, useId, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { cn } from '@/lib/cn';
import { NO_CAPTURE, SURFACE, onSurface } from '../surface';
import { type Pointing, useMarks } from './marks';
import { answerNote } from './perform';
import { hands } from './useHands';

const EVERY_MS = 250;
const NOTE_WIDTH = 320;
const NOTE_ROOM = 160;
const GAP = 8;

interface Box { top: number; left: number; width: number; height: number }

const same = (a: Box | null, b: Box | null) => a === b || (!!a && !!b && a.top === b.top && a.left === b.left && a.width === b.width && a.height === b.height);

function boxOf(el: Element | null): Box | null {
  if (!el?.isConnected) return null;
  const { top, left, width, height } = el.getBoundingClientRect();
  return { top, left, width, height };
}

/** Where `el` is on screen, followed as the page scrolls and changes. Timers, so a hidden tab costs nothing. */
function useBox(el: Element | null): Box | null {
  const [box, setBox] = useState<Box | null>(() => boxOf(el));
  useEffect(() => {
    const read = () => setBox((was) => { const now = boxOf(el); return same(was, now) ? was : now; });
    read();
    const timer = setInterval(read, EVERY_MS);
    window.addEventListener('scroll', read, { capture: true, passive: true });
    window.addEventListener('resize', read);
    return () => {
      clearInterval(timer);
      window.removeEventListener('scroll', read, { capture: true });
      window.removeEventListener('resize', read);
    };
  }, [el]);
  return box;
}

const around = (b: Box) => ({ top: b.top - 3, left: b.left - 3, width: b.width + 6, height: b.height + 6 });

function Flash({ el }: { el: Element }) {
  const box = useBox(el);
  return box && <div {...SURFACE} aria-hidden="true" style={around(box)}
    className="pointer-events-none fixed z-[60] rounded-md bg-copper/15 ring-2 ring-copper motion-safe:transition-all motion-safe:duration-150" />;
}

/** Below what it points at when there is room, else above; the page's top for the page as a whole. */
function notePlace(box: Box | null): { top: number; left: number } {
  const left = (x: number) => Math.max(GAP, Math.min(x, window.innerWidth - NOTE_WIDTH - GAP));
  if (!box) return { top: 64, left: left((window.innerWidth - NOTE_WIDTH) / 2) };
  const below = box.top + box.height + GAP;
  return { top: below + NOTE_ROOM < window.innerHeight ? below : Math.max(GAP, box.top - NOTE_ROOM), left: left(box.left) };
}

function Note({ pointing }: { pointing: Pointing }) {
  const box = useBox(pointing.el);
  const text = useId();
  const main = useRef<HTMLButtonElement>(null);
  // Takes the focus unless the person is busy on the page: the keyboard reaches Next at once.
  useEffect(() => {
    const at = document.activeElement;
    if (!at || at === document.body || onSurface(at)) main.current?.focus({ preventScroll: true });
  }, [pointing]);
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Escape') { e.stopPropagation(); answerNote(false); }
  };
  return (
    <>
      {box && <div {...SURFACE} aria-hidden="true" style={around(box)} className="pointer-events-none fixed z-[60] rounded-md ring-2 ring-copper ring-offset-2 ring-offset-bg" />}
      <div {...SURFACE} role="dialog" aria-label="The assistant points here" aria-describedby={text} onKeyDown={onKeyDown}
        style={{ ...notePlace(box), width: NOTE_WIDTH }}
        className={cn(NO_CAPTURE, 'fixed z-[61] grid gap-2 rounded-lg border border-copper bg-raised p-3 text-sm text-fg shadow-pop')}>
        <p id={text} className="break-words whitespace-pre-wrap">{pointing.note}</p>
        <div className="flex justify-end gap-2">
          {pointing.wait
            ? <><Button size="sm" variant="ghost" onClick={() => answerNote(false)}>Close</Button><Button ref={main} size="sm" variant="primary" onClick={() => answerNote(true)}>Next</Button></>
            : <Button ref={main} size="sm" onClick={() => answerNote(false)}>Got it</Button>}
        </div>
      </div>
    </>
  );
}

function Using() {
  return (
    <div {...SURFACE} role="status"
      className={cn(NO_CAPTURE, 'fixed top-3 left-[calc((100vw-var(--dock,0px))/2)] z-[61] flex -translate-x-1/2 items-center gap-3 rounded-full border border-line bg-raised py-1 pr-1 pl-3 text-sm text-fg shadow-pop')}>
      <MousePointerClick aria-hidden="true" className="size-4 shrink-0 text-copper motion-safe:animate-pulse" />
      <span>The assistant is using this page</span>
      <Button size="sm" onClick={() => hands.stop()}>Stop</Button>
    </div>
  );
}

export default function HandsLayer() {
  const { working, flash, pointing } = useMarks();
  return (
    <>
      {working && <Using />}
      {flash && <Flash el={flash} />}
      {pointing && <Note pointing={pointing} />}
    </>
  );
}
