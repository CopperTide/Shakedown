// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { branch, fork } from '@/api/branches';
import { experiment, fork as line, row, setup } from '@/features/experiments/fixtures';
import RetryRuns, { retryIds } from '@/features/experiments/RetryRuns';
import type { BranchDetail, Event } from '@/model/types';
import RetryButton from './RetryButton';
import { retry, retryAll, retryAt, retryable } from './retry';

vi.mock('@/api/branches', () => ({ branch: vi.fn(), fork: vi.fn() }));
afterEach(() => { cleanup(); vi.resetAllMocks(); });

const ev = (seq: number, kind: Event['kind'], agent: string | null = null) => ({ branch_id: 'b', seq, at: '2026-12-01T00:00:00Z', agent, kind, payload: {} }) as Event;
/** A run a provider error ended before any agent step: its start and its setup. */
const died = [ev(1, 'run_start'), ev(2, 'tool_call', 'setup')];
const forked = { branch_id: 'retry', start_seq: 3, moved_from: 1, reason: 'the run restarts from the first agent\'s start' };
const detail = (status: string, events = died) => ({ id: 'b', run_id: 'r', status, events }) as unknown as BranchDetail;

describe('retry', () => {
  it('is for what the platform failed, not what the agents did', () => {
    expect(['infra_error', 'interrupted'].map(retryable)).toEqual([true, true]);
    expect(['failed', 'passed', 'stopped', 'budget_exceeded', 'running'].some(retryable)).toBe(false);
  });

  it('reruns from the run start with no change, even when no agent step was recorded', async () => {
    vi.mocked(fork).mockResolvedValue(forked);
    expect(retryAt(died)).toBe(1);
    expect(retryAt([ev(1, 'run_start'), { ...ev(2, 'tool_call', 'setup'), payload: { error: 'no such disruption' } } as Event])).toBeNull();
    await retry('b', died);
    expect(fork).toHaveBeenCalledWith('b', { at_seq: 1 });
    expect(branch).not.toHaveBeenCalled();
  });

  it('reads the steps when not given, and refuses a run whose world never started', async () => {
    vi.mocked(branch).mockResolvedValueOnce(detail('infra_error')).mockResolvedValueOnce(detail('infra_error', []));
    vi.mocked(fork).mockResolvedValue(forked);
    await retry('b');
    expect(branch).toHaveBeenCalledWith('b', true);
    await expect(retry('b')).rejects.toThrow(/never set up/);
    expect(fork).toHaveBeenCalledTimes(1);
  });

  it('retries every run it is given, keeping the first error', async () => {
    vi.mocked(branch).mockResolvedValue(detail('infra_error'));
    vi.mocked(fork).mockResolvedValueOnce(forked).mockRejectedValueOnce(new Error('disk full')).mockResolvedValueOnce(forked);
    expect(await retryAll(['a', 'b', 'c'])).toEqual({ started: 2, error: 'disk full' });
  });
});

describe('an experiment\'s retry', () => {
  const e = experiment('x', [setup('A', [
    row('r1', [line('b1', null, 'passed')]),
    row('r2', [line('b2', null, 'infra_error')]),
    row('r3', [line('b3', null, 'infra_error'), line('b3f', 'b3', 'interrupted')]),
    row('r4', [line('b4', null, 'failed')]),
    row(null, [], undefined, { status: 'error' }),
  ])]);

  it('retries each run whose result the platform failed, from its first branch', () => {
    expect(retryIds(e)).toEqual(['b2', 'b3']);
  });

  it('is one button that retries them all, then reads the experiment again', async () => {
    vi.mocked(branch).mockResolvedValue(detail('infra_error'));
    vi.mocked(fork).mockResolvedValue(forked);
    const onRetried = vi.fn();
    render(<RetryRuns e={e} onRetried={onRetried} />);
    fireEvent.click(screen.getByRole('button', { name: 'Retry 2 runs' }));
    await waitFor(() => expect(onRetried).toHaveBeenCalled());
    expect(vi.mocked(fork).mock.calls.map(([id]) => id)).toEqual(['b2', 'b3']);
  });

  it('shows nothing when no run needs it', () => {
    const { container } = render(<RetryRuns e={experiment('y', [setup('A', [row('r1', [line('b1', null, 'passed')])])])} onRetried={() => {}} />);
    expect(container.innerHTML).toBe('');
  });
});

describe('a run\'s Retry', () => {
  const at = (d: BranchDetail) => render(<MemoryRouter><RetryButton runId="r" d={d} /></MemoryRouter>);

  it('shows on a run the platform failed and forks it from the start', async () => {
    vi.mocked(fork).mockResolvedValue(forked);
    at(detail('infra_error'));
    fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
    await waitFor(() => expect(fork).toHaveBeenCalledWith('b', { at_seq: 1 }));
  });

  it('hides on a run the agents ended, and on one with no start to go back to', () => {
    at(detail('failed'));
    at(detail('infra_error', []));
    expect(screen.queryByRole('button')).toBeNull();
  });
});
