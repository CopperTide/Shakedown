// Keeps a growing list at its end while the reader is there, and leaves them alone once they
// scroll up or open something. A call that needs a decision comes first: it is brought into view.
import { type RefObject, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';

/** How close to the end still counts as being there, in pixels. */
const NEAR = 48;
const MARGIN = 12;

const atEnd = (box: Element) => box.scrollHeight - box.scrollTop - box.clientHeight < NEAR;

/** Whether all of `card`, its buttons too, is in view; of one too tall for the box, its top. */
function inView(card: Element, box: Element): boolean {
  const [c, b] = [card.getBoundingClientRect(), box.getBoundingClientRect()];
  return c.top >= b.top - 1 && (c.bottom <= b.bottom + 1 || c.height > b.height - MARGIN);
}

/** Calls `resized` when the size of the box or what is in it changes. */
function useSizes(box: RefObject<HTMLElement | null>, content: RefObject<HTMLElement | null>, resized: () => void) {
  useLayoutEffect(() => {
    if (typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(resized);
    if (box.current) observer.observe(box.current);
    if (content.current) observer.observe(content.current);
    return () => observer.disconnect();
  }, [box, content, resized]);
}

/** Jumps when the conversation is first drawn, when a call starts to wait and when a question is sent. */
function useJumps(jump: () => void, waiting: number | null, sent: unknown) {
  useEffect(() => { jump(); }, [jump]);
  useEffect(() => { if (waiting !== null) jump(); }, [waiting, jump]);
  useEffect(() => { if (sent) jump(); }, [sent, jump]);
}

/** `waiting`: the call that needs a decision, drawn with `data-waiting`; `sent` changes with each question. */
export function useFollow(waiting: number | null, sent: unknown) {
  const boxRef = useRef<HTMLDivElement>(null);
  const contentRef = useRef<HTMLDivElement>(null);
  const following = useRef(true);
  const lastTop = useRef(0);
  /** What matters is out of view: the end, or the call that waits. */
  const [away, setAway] = useState(false);

  const look = useCallback(() => {
    const box = boxRef.current;
    if (!box) return;
    const card = box.querySelector('[data-waiting]');
    setAway(card ? !inView(card, box) : !atEnd(box));
  }, []);

  const jump = useCallback(() => {
    const box = boxRef.current;
    if (!box) return;
    following.current = true;
    const card = box.querySelector('[data-waiting]');
    if (card) box.scrollTop += card.getBoundingClientRect().top - box.getBoundingClientRect().top - MARGIN;
    else box.scrollTop = box.scrollHeight;
    lastTop.current = box.scrollTop;
    look();
  }, [look]);

  const onScroll = useCallback(() => {
    const box = boxRef.current;
    if (!box) return;
    // Only moving up stops following: new text also leaves the end behind, until it is followed.
    if (atEnd(box)) following.current = true;
    else if (box.scrollTop < lastTop.current - 1) following.current = false;
    lastTop.current = box.scrollTop;
    look();
  }, [look]);

  /** The reader opened something: it stays where it is. */
  const hold = useCallback(() => { following.current = false; }, []);

  const grown = useCallback(() => { (following.current ? jump : look)(); }, [jump, look]);

  useSizes(boxRef, contentRef, grown);
  useJumps(jump, waiting, sent);
  return { boxRef, contentRef, away, jump, onScroll, hold };
}
