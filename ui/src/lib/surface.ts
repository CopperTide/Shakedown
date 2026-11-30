// What marks the assistant's own surface, portals included: the panel, its menus, the buttons
// that open it, and what it draws on the page. Nothing on it counts as something the person did or
// selected on the page, product analytics neither captures nor replays it (`ph-no-capture`), and
// the assistant never reads or uses it.
import { createContext, useContext } from 'react';
import { cn } from './cn';

/** Spread on each root of the surface. Its class names go with `NO_CAPTURE`. */
export const SURFACE = { 'data-assistant': '' } as const;
export const NO_CAPTURE = 'ph-no-capture';

/** Whether `node` is on the assistant's surface. */
export function onSurface(node: Node | EventTarget | null): boolean {
  const el = node instanceof Element ? node : node instanceof Node ? node.parentElement : null;
  return !!el?.closest('[data-assistant]');
}

/** Whether props spread `SURFACE`: a layer that belongs to the assistant itself. */
export const isSurface = (props: object) => 'data-assistant' in props;

/**
 * True inside the assistant's surface. A portal opened there (a hint, a tooltip, a menu) renders
 * elsewhere in the page, so it reads this to be on the surface too: no caller has to remember it.
 */
export const SurfaceContext = createContext(false);

/** What a portal's root spreads: `SURFACE` and `NO_CAPTURE` when it opened inside the assistant (or `own`). */
export function useSurfaceRoot(className?: string, own = false): { 'data-assistant'?: ''; className: string } {
  const inside = useContext(SurfaceContext) || own;
  return inside ? { ...SURFACE, className: cn(className, NO_CAPTURE) } : { className: cn(className) };
}
