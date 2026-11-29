// What marks the assistant's own surface, portals included: the panel, its menus and the buttons
// that open it. Nothing on it counts as something the person did or selected on the page, and
// product analytics neither captures nor replays it (`ph-no-capture`).

/** Spread on each root of the surface. Its class names go with `NO_CAPTURE`. */
export const SURFACE = { 'data-assistant': '' } as const;
export const NO_CAPTURE = 'ph-no-capture';

/** Whether `node` is on the assistant's surface. */
export function onSurface(node: Node | EventTarget | null): boolean {
  const el = node instanceof Element ? node : node instanceof Node ? node.parentElement : null;
  return !!el?.closest('[data-assistant]');
}
