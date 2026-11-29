// The docked panel's left edge: drag it, or move it with ←/→, to change the width.
import type { KeyboardEvent, PointerEvent } from 'react';
import { nudge } from '@/lib/split';
import { WIDTHS } from './dockSize';

export default function DockHandle({ width, onWidth }: { width: number; onWidth: (width: number) => void }) {
  const onPointerMove = (e: PointerEvent<HTMLDivElement>) => {
    if (e.currentTarget.hasPointerCapture(e.pointerId)) onWidth(window.innerWidth - e.clientX);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const next = nudge(width, e.key, e.shiftKey);
    if (next === null) return;
    e.preventDefault();
    onWidth(next);
  };
  return (
    <div role="separator" aria-orientation="vertical" aria-label="Resize the assistant" tabIndex={0}
      aria-valuenow={width} aria-valuemin={WIDTHS.min} aria-valuemax={WIDTHS.max}
      onPointerDown={(e) => { e.preventDefault(); e.currentTarget.setPointerCapture(e.pointerId); }} onPointerMove={onPointerMove} onKeyDown={onKeyDown}
      className="group absolute inset-y-0 -left-1 z-10 flex w-2 cursor-col-resize touch-none justify-center">
      <span className="h-full w-px group-hover:w-0.5 group-hover:bg-accent group-focus-visible:w-0.5 group-focus-visible:bg-accent" />
    </div>
  );
}
