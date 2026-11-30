// A layer's content (a dialog, a menu, a popover). One opened inside the assistant is on its
// surface. One of the page stays open while the person uses the assistant beside it: pressing
// Approve there, focusing it or pressing Esc in it is not a press outside. Otherwise approving a
// step in an open dialog would close the dialog, and its form with it.
import { isSurface, onSurface, useSurfaceRoot } from '@/lib/surface';

interface Outside { target: EventTarget | null; preventDefault: () => void }

const keep = <E extends Outside>(own: boolean, handler: ((e: E) => void) | undefined) => (e: E) => {
  handler?.(e);
  if (!own && onSurface(e.target)) e.preventDefault();
};

/** What the layer's content spreads after its props: its class names, its mark and its handlers, after its own. */
export function useLayer<I extends Outside, K extends Outside>(
  props: { onInteractOutside?: (e: I) => void; onEscapeKeyDown?: (e: K) => void }, className: string,
) {
  const root = useSurfaceRoot(className, isSurface(props));
  const own = 'data-assistant' in root;
  return { ...root, onInteractOutside: keep(own, props.onInteractOutside), onEscapeKeyDown: keep(own, props.onEscapeKeyDown) };
}
