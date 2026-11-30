// A modal layer of the page (a Radix dialog or menu) keeps the focus in it and stops the rest of the
// page from scrolling: it listens on the document. The assistant beside it must still take the focus
// and scroll, or the person couldn't approve a step with the keyboard while the dialog stays open.
// So focus moving between the page and the assistant, and scrolling the assistant, stop at the
// body. The page's own handlers, the assistant's and React's all sit below it and still hear them.
import { onSurface } from '../surface';

/** Focus came to the assistant from the page (or from nowhere). */
function focusIn(e: FocusEvent) {
  if (onSurface(e.target) && !onSurface(e.relatedTarget)) e.stopPropagation();
}

/** Focus left the page for the assistant. */
function focusOut(e: FocusEvent) {
  if (!onSurface(e.target) && onSurface(e.relatedTarget)) e.stopPropagation();
}

function scrolled(e: Event) {
  if (onSurface(e.target)) e.stopPropagation();
}

const SCROLLS = ['wheel', 'touchstart', 'touchmove'] as const;

/** Starts guarding; returns how to stop. */
export function guardLayers(): () => void {
  const { body } = document;
  body.addEventListener('focusin', focusIn);
  body.addEventListener('focusout', focusOut);
  SCROLLS.forEach((name) => body.addEventListener(name, scrolled, { passive: true }));
  return () => {
    body.removeEventListener('focusin', focusIn);
    body.removeEventListener('focusout', focusOut);
    SCROLLS.forEach((name) => body.removeEventListener(name, scrolled));
  };
}
