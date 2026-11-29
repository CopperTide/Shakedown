import { type KeyboardEvent, type PointerEvent, type ReactNode, useRef, useState } from 'react';
import { cn } from '@/lib/cn';
import { type Limits, clampWidth, nudge, readWidth, storeWidth } from '@/lib/split';

/** The side panel's width and the handlers of the drag handle. */
function useSideWidth(storageKey: string, initial: number, limits: Limits) {
  const [width, setWidth] = useState(() => clampWidth(readWidth(storageKey, initial), limits));
  const root = useRef<HTMLDivElement>(null);
  const set = (w: number) => {
    const next = clampWidth(w, limits, root.current?.clientWidth ?? Infinity);
    setWidth(next);
    storeWidth(storageKey, next);
  };
  const onPointerDown = (e: PointerEvent<HTMLDivElement>) => {
    const box = root.current?.getBoundingClientRect();
    if (!box) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    const move = (ev: globalThis.PointerEvent) => set(box.right - ev.clientX);
    const up = () => { window.removeEventListener('pointermove', move); window.removeEventListener('pointerup', up); };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const w = nudge(width, e.key, e.shiftKey);
    if (w == null) return;
    e.preventDefault();
    set(w);
  };
  return { width, root, onPointerDown, onKeyDown };
}

/**
 * A main area and a side panel on the right that the reader can resize; stacked when there is little
 * room (the page narrows when the assistant is docked, so its own width counts, not the window's).
 * `expanded` gives the side panel the whole width (the main area stays mounted, hidden).
 */
export function Split({ main, side, storageKey, initial = 420, limits = { min: 300, max: 760 }, className, expanded = false }: {
  main: ReactNode; side: ReactNode; storageKey: string; initial?: number; limits?: Limits; className?: string; expanded?: boolean;
}) {
  const s = useSideWidth(storageKey, initial, limits);
  return (
    <div className="@container"><div ref={s.root} className={cn('flex min-h-0 flex-col gap-3 @min-[720px]:flex-row @min-[720px]:gap-0', className)} style={{ ['--side-w' as string]: `${s.width}px` }}>
      <div className={cn('min-w-0 flex-1', expanded && 'hidden')}>{main}</div>
      <div role="separator" aria-orientation="vertical" aria-label="Resize the side panel" aria-valuenow={s.width}
        aria-valuemin={limits.min} aria-valuemax={limits.max} tabIndex={0}
        onPointerDown={s.onPointerDown} onKeyDown={s.onKeyDown}
        className={cn('group hidden w-3 shrink-0 cursor-col-resize touch-none justify-center', !expanded && '@min-[720px]:flex')}>
        <span className="h-full w-px bg-line group-hover:w-0.5 group-hover:bg-accent group-focus-visible:w-0.5 group-focus-visible:bg-accent" />
      </div>
      <aside className={cn('min-w-0', expanded ? 'flex-1' : '@min-[720px]:w-[var(--side-w)] @min-[720px]:max-w-[calc(100%-372px)] @min-[720px]:shrink-0')}>{side}</aside>
    </div></div>
  );
}
