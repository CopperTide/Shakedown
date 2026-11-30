import { describe, expect, it } from 'vitest';
import { notePlace } from './notePlace';

const box = { top: 70, left: 1200, width: 100, height: 40 };

describe('where a note goes', () => {
  it('never over the docked panel: it starts far enough left of it, whatever its width', () => {
    expect(notePlace(box, 900).left).toBe('max(8px, min(1200px, 100vw - var(--dock, 0px) - 328px))');
    expect(notePlace(null, 900).left).toBe('max(8px, (100vw - var(--dock, 0px) - 320px) / 2)');
  });
  it('below what it points at when there is room, else above', () => {
    expect(notePlace(box, 900).top).toBe(118);
    expect(notePlace({ ...box, top: 800 }, 900).top).toBe(640);
    expect(notePlace({ ...box, top: 40 }, 200).top).toBe(8);
  });
});
