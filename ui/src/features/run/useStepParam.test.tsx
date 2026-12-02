// @vitest-environment jsdom
// The world view's step lives in the address (`?step=`): a shared or reloaded link opens at that step, scrubbing
// and playback replace the history entry instead of piling one up per step, and a step that is no stop snaps.
import { act, cleanup, render } from '@testing-library/react';
import { createMemoryRouter, RouterProvider } from 'react-router-dom';
import { afterEach, describe, expect, it } from 'vitest';
import { atFor, type Stop } from '@/features/views/points';
import { useStepParam } from './useStepParam';

let setStep: ReturnType<typeof useStepParam>[1] = () => {};

function Probe() {
  const [step, set] = useStepParam();
  setStep = set;
  return <span data-testid="step">{step ?? 'none'}</span>;
}

const open = (url: string) => {
  const router = createMemoryRouter([{ path: '/world/:runId/:branchId', element: <Probe /> }], { initialEntries: [url] });
  const view = render(<RouterProvider router={router} />);
  return { router, step: () => view.getByTestId('step').textContent };
};

describe('useStepParam', () => {
  afterEach(cleanup);

  it('opens at the step in the address and keeps the other parameters', () => {
    const { router, step } = open('/world/r/b?screen=impact&step=300');
    expect(step()).toBe('300');
    act(() => setStep(522));
    expect(router.state.location.search).toBe('?screen=impact&step=522');
  });

  it('replaces the history entry while scrubbing or playing', () => {
    const { router, step } = open('/world/r/b');
    expect(step()).toBe('none');
    for (const s of [3, 7, 12]) act(() => setStep(s));
    act(() => setStep((cur) => (cur ?? 0) + 1));
    expect(step()).toBe('13');
    expect(router.state.historyAction).toBe('REPLACE');
    act(() => { void router.navigate(-1); });
    expect(router.state.location.search).toBe('?step=13'); // nothing behind it to go back to
  });

  it('reads a malformed step as none', () => {
    expect(open('/world/r/b?step=abc').step()).toBe('none');
    cleanup();
    expect(open('/world/r/b?step=1.5').step()).toBe('none');
  });
});

describe('atFor (the stop a step opens at)', () => {
  const stops: Stop[] = [2, 3, 300, 612].map((seq) => ({ seq, at: String(seq), clockMs: seq * 1000 }));
  stops.push({ seq: 700, at: 'final', clockMs: 612_000 });

  it('snaps an in-between, too-early or too-late step to a stop, and none to the end', () => {
    expect(atFor(stops, 300)).toEqual({ at: '300', seq: 300 });
    expect(atFor(stops, 7)).toEqual({ at: '3', seq: 3 });
    expect(atFor(stops, -4)).toEqual({ at: '2', seq: 2 });
    expect(atFor(stops, 99_999_999)).toEqual({ at: 'final', seq: 700 });
    expect(atFor(stops, null)).toEqual({ at: 'final', seq: 700 });
    expect(atFor([], 300)).toEqual({ at: null, seq: null });
  });
});
