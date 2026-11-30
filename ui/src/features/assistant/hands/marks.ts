// What the assistant shows on the page while it uses it: that it does ("The assistant is using this
// page"), a short highlight on the control it uses, and a note pointing at something. Outside
// React, so that the hands can set it; the layer draws it.
import { useSyncExternalStore } from 'react';

export const FLASH_MS = 900;

export interface Pointing {
  /** What it points at; null for the page as a whole. */
  el: Element | null;
  note: string;
  /**
   * It waits for the person to press Next, and goes when its request does. One that doesn't wait is
   * what they asked to see: it stays after its answer ended, until they close it or the page moves on.
   */
  wait: boolean;
}

export interface Marks {
  /** The conversation whose answer uses the page now. */
  working: string | null;
  flash: Element | null;
  pointing: Pointing | null;
}

let marks: Marks = { working: null, flash: null, pointing: null };
const readers = new Set<() => void>();
let unflash: ReturnType<typeof setTimeout> | undefined;

export const getMarks = () => marks;

export function setMarks(next: Partial<Marks>) {
  marks = { ...marks, ...next };
  readers.forEach((r) => r());
}

function subscribe(reader: () => void) {
  readers.add(reader);
  return () => { readers.delete(reader); };
}

export const useMarks = () => useSyncExternalStore(subscribe, getMarks);

/** Highlights the control being used, for a moment. */
export function flash(el: Element) {
  clearTimeout(unflash);
  setMarks({ flash: el });
  unflash = setTimeout(() => setMarks({ flash: null }), FLASH_MS);
}
