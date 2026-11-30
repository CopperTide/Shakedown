// Refs for elements. An element keeps its ref for as long as it exists, so the same control has
// the same ref in each look, and a small change on the page makes a small change in what is read.

const refs = new WeakMap<Element, string>();
const elements = new Map<string, WeakRef<Element>>();
let made = 0;

/** Refs of elements the browser has dropped, so that the map doesn't grow for ever. */
function sweep() {
  for (const [ref, held] of elements) if (!held.deref()) elements.delete(ref);
}

export function refOf(el: Element): string {
  const known = refs.get(el);
  if (known) return known;
  made += 1;
  if (made % 1000 === 0) sweep();
  const ref = `e${made}`;
  refs.set(el, ref);
  elements.set(ref, new WeakRef(el));
  return ref;
}

/** The element with `ref`, while it is on the page. */
export function elementOf(ref: string): Element | null {
  const el = elements.get(ref)?.deref();
  return el?.isConnected ? el : null;
}
