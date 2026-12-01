// The one status vocabulary: what each shaked status says, short reasons, and several runs as one.
import { describe, expect, it } from 'vitest';
import { combine, reasonOf, saidOf } from './status';

describe('status vocabulary', () => {
  it('maps_every_shaked_status_to_five_words', () => {
    const word = (status: string, error: string | null = null) => saidOf({ status, error });
    expect(word('passed')).toEqual({ status: 'done' });
    expect(word('failed')).toEqual({ status: 'done' });
    expect(word('failed', 'the lead failed: TimeoutError: timed out')).toMatchObject({ status: 'failed', reason: 'Timed out' });
    expect(word('running').status).toBe('running');
    expect(word('starting').status).toBe('running');
    expect(word('queued').status).toBe('queued');
    expect(word('pending').status).toBe('queued');
    expect(word('budget_exceeded', 'spend estimate passed its limit')).toMatchObject({ status: 'stopped', reason: 'Spend cap' });
    expect(word('stopped')).toEqual({ status: 'stopped', reason: 'By you' });
    expect(word('interrupted')).toMatchObject({ status: 'failed', reason: 'Interrupted' });
    expect(word('missing')).toMatchObject({ status: 'failed', reason: 'Deleted' });
    expect(word('infra_error', 'boom').error).toBe('boom');
  });

  it('says_a_failure_in_at_most_four_words', () => {
    expect(reasonOf('the lead failed: model call failed (502): upstream request failed: error sending request')).toBe('Lost connection');
    expect(reasonOf('ToolError: fd_list_jobs: Fleetbase refused')).toBe('Tool error');
    expect(reasonOf('model call failed: invalid model')).toBe('Model error');
    expect(reasonOf('something odd')).toBe('Error');
    expect(reasonOf(null)).toBe('Error');
    for (const e of ['a', 'timeout', 'rate limit 429', 'the agent says it failed']) expect(reasonOf(e).split(' ').length).toBeLessThanOrEqual(4);
  });

  it('several_runs_read_as_one', () => {
    const done = { status: 'done' as const };
    const failed = { status: 'failed' as const, reason: 'Lost connection' };
    expect(combine([failed, done])).toEqual(done);
    expect(combine([done, { status: 'running' }])).toEqual({ status: 'running' });
    expect(combine([done, { status: 'queued' }])).toEqual({ status: 'running' });
    expect(combine([{ status: 'queued' }])).toEqual({ status: 'queued' });
    expect(combine([failed, { status: 'stopped', reason: 'Spend cap' }])).toEqual({ status: 'stopped', reason: 'Spend cap' });
    expect(combine([{ status: 'failed', reason: 'Old' }, failed])).toEqual(failed);
    expect(combine([])).toEqual({ status: 'queued' });
  });
});
