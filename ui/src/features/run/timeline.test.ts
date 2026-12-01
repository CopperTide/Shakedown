import { describe, expect, it } from 'vitest';
import type { Event, EventKind, Team } from '@/model/types';
import { changedFields, rowKeys, summarize } from './timeline';

const team: Team = {
  id: 't', name: 't',
  agents: [
    { id: 'triage', name: 'Triage', kind: 'claude_code', model: null, prompt: '' },
    { id: 'resolver', name: 'Resolver', kind: 'claude_code', model: null, prompt: '' },
  ],
};
const ev = (seq: number, agent: string | null, kind: EventKind, payload: unknown = {}): Event =>
  ({ branch_id: 'b', seq, at: '', agent, kind, payload }) as Event;


const end = (seq: number, p: object) => ev(seq, 'triage', 'agent_end', p);
const br = { start_seq: null, created_at: '2026-01-01T00:00:00Z', ended_at: '2026-01-01T00:00:10Z', status: 'passed' as const };

describe('summarize', () => {
  it('sums agent_end, single source, seconds from timestamps', () => {
    const s = summarize(br, [end(2, { tokens: 10, cost_usd: 0.5, cost_source: 'openrouter' }), end(5, { tokens: 5, cost_usd: 0.25, cost_source: 'openrouter' })]);
    expect(s).toMatchObject({ seconds: 10, tokens: 15, cost_usd: 0.75, cost_source: 'openrouter', scope: null, live: false });
  });
  it('mixed sources and null cost', () => {
    const m = summarize(br, [end(2, { tokens: 1, cost_usd: 1, cost_source: 'openrouter' }), end(3, { tokens: 1, cost_usd: 1, cost_source: 'api_equivalent_estimate' })]);
    expect(m.cost_source).toBe('mixed');
    const n = summarize(br, [end(2, { tokens: 1, cost_usd: null, cost_source: null }), end(3, { tokens: 1, cost_usd: 1, cost_source: 'openrouter' })]);
    expect(n.cost_usd).toBeNull();
  });
  it('forked counts only own events; running uses now', () => {
    const s = summarize({ ...br, start_seq: 4, ended_at: null, status: 'running' },
      [end(2, { tokens: 100, cost_usd: 9, cost_source: 'openrouter' }), end(6, { tokens: 7, cost_usd: 1, cost_source: 'openrouter' })],
      Date.parse('2026-01-01T00:00:03Z'));
    expect(s).toMatchObject({ tokens: 7, cost_usd: 1, seconds: 3, live: true, scope: 'since fork at step 4' });
  });
  it('counts what an agent still running has spent, from its model calls', () => {
    const call = (seq: number, agent: string, cost: number) =>
      ev(seq, agent, 'model_call', { cost_usd: cost, cost_source: 'openrouter', usage: { total_tokens: 100 } });
    const live = { ...br, start_seq: 4, ended_at: null, status: 'running' as const };
    // Nobody has ended yet: the fork's own model calls, not the inherited one at step 2.
    const s = summarize(live, [call(2, 'triage', 5), call(5, 'triage', 0.3), call(6, 'lead', 0.2)]);
    expect(s).toMatchObject({ cost_usd: 0.5, tokens: 200, cost_source: 'openrouter' });
    // An agent that ended counts its agent_end once; one still running counts its calls.
    const m = summarize(live, [call(5, 'triage', 0.3), end(7, { tokens: 7, cost_usd: 1, cost_source: 'openrouter' }), call(8, 'lead', 0.25)]);
    expect(m).toMatchObject({ cost_usd: 1.25, tokens: 107 });
  });
});

describe('changedFields', () => {
  const agents = team.agents.map((a) => ({ ...a, model: 'sonnet', prompt: 'p' }));
  it('ignores whitespace prompt edits and unchanged values', () => {
    expect(changedFields(agents, { triage: { prompt: ' p ' }, resolver: { model: 'sonnet', kind: 'claude_code' } })).toEqual({});
  });
  it('an emptied model box keeps the agent\'s model, never the provider default', () => {
    expect(changedFields(agents, { triage: { model: '  ' } })).toEqual({});
    // A mode or provider changed and changed back leaves an empty box: still the parent's model.
    expect(changedFields(agents, { triage: { kind: 'claude_code', model: '' } })).toEqual({});
    const open = agents.map((a) => ({ ...a, kind: 'open' as const, provider: 'openrouter', model: 'deepseek/x' }));
    expect(changedFields(open, { triage: { provider: 'openrouter', model: '' } })).toEqual({});
  });
  it('a new provider with an empty box takes that provider\'s default', () => {
    const open = agents.map((a) => ({ ...a, kind: 'open' as const, provider: 'openrouter', model: 'deepseek/x' }));
    expect(changedFields(open, { triage: { provider: 'anthropic', model: '' } })).toEqual({ triage: { provider: 'anthropic', model: '' } });
  });
  it('blank model on an unset model is no change', () => {
    const unset = agents.map((a) => ({ ...a, model: null }));
    expect(changedFields(unset, { triage: { model: '' } })).toEqual({});
  });
  it('a mode change with a cleared model box sends just the mode', () => {
    expect(changedFields(agents, { triage: { kind: 'codex', model: '' } })).toEqual({ triage: { kind: 'codex' } });
    expect(changedFields(agents, { triage: { kind: 'codex', model: 'gpt-x' } })).toEqual({ triage: { kind: 'codex', model: 'gpt-x' } });
  });
  it('keeps real changes, trimmed', () => {
    expect(changedFields(agents, { triage: { model: ' opus ', prompt: 'q ' , kind: 'codex' } })).toEqual({ triage: { model: 'opus', prompt: 'q', kind: 'codex' } });
  });
});

describe('rowKeys', () => {
  it('drops wildcard reads and dedups, writes first', () => {
    expect(rowKeys(['orders/#W1'], ['orders/*', 'users/u1', 'orders/#W1'])).toEqual({ keys: ['orders/#W1', 'users/u1'], more: 0 });
  });
  it('caps at 50 and reports the rest', () => {
    const reads = Array.from({ length: 53 }, (_, i) => `products/p${i}`);
    const r = rowKeys([], reads);
    expect(r.keys).toHaveLength(50);
    expect(r.more).toBe(3);
  });
});
