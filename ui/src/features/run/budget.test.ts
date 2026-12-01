import { describe, expect, it } from 'vitest';
import { forkBody } from '@/api/branches';
import { capLine, capOf, forkCapProblem, inheritedCapText } from './budget';

describe('a branch spend cap', () => {
  it('shows the spend against the cap, the live estimate first, and nothing without a cap', () => {
    expect(capLine({ max_cost_usd: 4, estimate_usd: 1.5 }, 0.2)).toBe('$1.50 of $4.00');
    expect(capLine({ max_cost_usd: 4, estimate_usd: null }, 0.25)).toBe('$0.25 of $4.00');
    expect(capLine({ max_cost_usd: 4, estimate_usd: null }, null)).toBe('$4.00');
    expect(capLine({ max_cost_usd: null, estimate_usd: 1 }, 1)).toBeNull();
    expect(capLine(undefined, 1)).toBeNull();
  });

  it("an empty fork cap keeps the run's, which the empty box names", () => {
    expect(capOf('  ')).toBeUndefined();
    expect(forkCapProblem('')).toBeNull();
    expect(inheritedCapText({ max_cost_usd: 4, estimate_usd: null })).toBe("$4.00 (this run's cap)");
    expect(inheritedCapText(undefined)).toBe('No cap (as this run)');
  });

  it('a fork cap is a positive number of dollars', () => {
    expect(forkCapProblem('1.5')).toBeNull();
    for (const bad of ['0', '-2', 'abc']) expect(forkCapProblem(bad)).toContain('positive number');
  });

  it('the fork request carries the cap only when one is asked for', () => {
    expect(forkBody({ at_seq: 3 })).toEqual({ at_seq: 3, changes: {}, restore: 'exact' });
    expect(forkBody({ at_seq: 3, max_cost_usd: 1.5 })).toEqual({ at_seq: 3, changes: {}, restore: 'exact', max_cost_usd: 1.5 });
    const team = { id: 't', name: 'T', agents: [] };
    expect(forkBody({ at_seq: 3, team, max_cost_usd: 2 })).toEqual({ at_seq: 3, restore: 'exact', team, max_cost_usd: 2 });
  });
});
