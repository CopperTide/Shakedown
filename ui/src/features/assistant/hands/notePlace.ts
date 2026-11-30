// Where a note goes beside what it points at. Its left edge is CSS, so it follows the docked
// panel's width (`--dock`) and never covers the panel.

export const NOTE_WIDTH = 320;
const NOTE_ROOM = 160;
const GAP = 8;

export interface Box { top: number; left: number; width: number; height: number }

/** Below `box` when a window this high has room, else above it; near the page's top when there is none. */
export function notePlace(box: Box | null, windowHeight: number): { top: number; left: string } {
  if (!box) return { top: 64, left: `max(${GAP}px, (100vw - var(--dock, 0px) - ${NOTE_WIDTH}px) / 2)` };
  const below = box.top + box.height + GAP;
  return {
    top: below + NOTE_ROOM < windowHeight ? below : Math.max(GAP, box.top - NOTE_ROOM),
    left: `max(${GAP}px, min(${box.left}px, 100vw - var(--dock, 0px) - ${NOTE_WIDTH + GAP}px))`,
  };
}
