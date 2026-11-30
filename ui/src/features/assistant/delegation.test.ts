// A `delegate` call read field by field: rows while subagents work, results once they ended, and
// whatever an older or newer shaked sends.
import { describe, expect, it } from 'vitest';
import type { RunSummary } from '@/model/types';
import {
  type Subagent, delegationOf, doingText, hasSubagents, news, quotedBranches, runOfBranch, shortTask, stateLine, stepPage, unverifiedWhy,
} from './delegation';
import { switchedTo } from './events';
import { tool, user } from './testing';
import { toolTitle } from './toolTitles';

const TASKS = { tasks: [{ agent: 'trace-investigator', task: 'Why did b1 fail?' }, { agent: 'run-comparer', task: 'Compare b1 and b2.' }] };
const row = (agent: string, state: string, more = {}) => ({ agent, task: `Task of ${agent}`, state, steps: 3, cost_usd: 0.012, ...more });
const claim = (verified: boolean, evidence: unknown[], problem?: string) => ({ claim: 'The batch was released early.', verified, evidence, ...(problem ? { problem } : {}) });
const quote = (step: number, problem?: string) => ({ branch: 'b1', step, quote: 'release the batch now', ...(problem ? { problem } : {}) });
const one = (s: Partial<Subagent>): Subagent => ({
  agent: 'a', task: 't', state: 'working', steps: 0, cost: 0, doing: '', report: null, limit: '', error: '', found: '', ...s,
});

describe('a delegate call', () => {
  it('takes rows while it runs, then the results in the order of the tasks', () => {
    const running = tool(1, 'delegate', TASKS, { state: 'running', subagents: [row('trace-investigator', 'working', { doing: 'thinking' }), row('run-comparer', 'waiting')] as never });
    expect(delegationOf(running).subagents.map((s) => [s.agent, s.state, s.doing])).toEqual([['trace-investigator', 'working', 'thinking'], ['run-comparer', 'waiting', '']]);
    const result = { results: [
      { agent: 'trace-investigator', task: 'x', state: 'reported', steps: 4, usage: { cost_usd: 0.02 }, report: { answer: 'It ran early.', claims: [claim(true, [quote(17)]), claim(false, [])], open_questions: ['Who approved it?', 3] } },
      { agent: 'run-comparer', task: 'y', state: 'failed', limit: 'calls', error: 'it ran out of model calls', found: 'b2 waited longer', steps: 15, usage: { cost_usd: 0.4 } },
    ] };
    const done = delegationOf(tool(1, 'delegate', TASKS, { result }));
    expect(done.cut).toBe(false);
    const [reported, failed] = done.subagents;
    expect([reported.steps, reported.cost, reported.report?.openQuestions]).toEqual([4, 0.02, ['Who approved it?']]);
    expect(reported.report?.claims.map((c) => c.verified)).toEqual([true, false]);
    expect([failed.state, failed.limit, failed.found]).toEqual(['failed', 'calls', 'b2 waited longer']);
  });

  it('draws from what there is: an unknown state, a result cut to text, a call from before rows, an open row of an ended call', () => {
    const odd = delegationOf(tool(1, 'delegate', TASKS, { subagents: [row('trace-investigator', 'paused'), row('run-comparer', 'working')] as never, result: '{"results": [{"agent": "tr' }));
    expect(odd.cut).toBe(true);
    expect(odd.subagents.map((s) => s.state)).toEqual(['paused', 'stopped']);
    expect(stateLine(odd.subagents[0]).text).toBe('Paused');
    const bare = delegationOf(tool(1, 'delegate', TASKS, { state: 'running' }));
    expect(bare.subagents.map((s) => [s.agent, s.task, s.state, s.steps])).toEqual([['trace-investigator', 'Why did b1 fail?', 'waiting', null], ['run-comparer', 'Compare b1 and b2.', 'waiting', null]]);
    const junk = delegationOf(tool(1, 'delegate', 'nope', { subagents: 'nope' as never, result: { results: [null, { report: 'x' }] } }));
    expect(junk.subagents.map((s) => [s.agent, s.state, s.report])).toEqual([['subagent', 'unknown', null], ['subagent', 'unknown', null]]);
  });

  it('is a card once there are subagents; a call refused before any started is a call like any other', () => {
    expect(hasSubagents(tool(1, 'delegate', TASKS, { state: 'running' }))).toBe(true);
    expect(hasSubagents(tool(1, 'delegate', TASKS, { state: 'failed', result: 'there is no subagent "spy", so nothing ran.' }))).toBe(false);
    expect(hasSubagents(tool(1, 'delegate', TASKS, { state: 'failed', result: { results: [{ state: 'failed' }] } }))).toBe(true);
  });

  it('is titled by who it asks, in each state', () => {
    expect(toolTitle(tool(1, 'delegate', TASKS, { state: 'running' }))).toBe('Asking 2 subagents');
    expect(toolTitle(tool(1, 'delegate', { tasks: [TASKS.tasks[0]] }))).toBe('Asked trace-investigator');
    expect(toolTitle(tool(1, 'delegate', {}, { state: 'failed' }))).toBe('Ask subagents');
  });
});

describe('a subagent', () => {
  it('says what it does now in words, not as a tool and its JSON', () => {
    expect(doingText('thinking')).toBe('Thinking');
    expect(doingText('writing its report')).toBe('Writing its report');
    expect(doingText('runs_steps {"id":"b1","from":12,"to":20}')).toBe('Reading steps 12 to 20');
    expect(doingText('runs_steps {"id":"b1","from":12,"to"…')).toBe('Reading the steps of the run');
    expect(doingText('read_run: part 3 of 9')).toBe('Reading the whole run: part 3 of 9');
  });

  it('says how it ended, loud when it failed or a claim is unverified', () => {
    const report = { answer: 'a', claims: [{ claim: 'c', verified: false, problem: '', evidence: [] }], openQuestions: [] };
    expect(stateLine(one({ state: 'reported', report, limit: 'time' }))).toEqual({ text: 'Reported · 1 claim, 1 unverified · Ran out of time', tone: 'warn' });
    expect(stateLine(one({ state: 'failed', limit: 'calls', error: 'its reply was cut off' }))).toEqual({ text: 'Used all its model calls · Its reply was cut off', tone: 'alarm' });
    expect(stateLine(one({ state: 'failed' })).text).toBe('Ended without a report');
    expect(stateLine(one({ state: 'failed', limit: 'tokens' })).text).toBe('Reached a limit (tokens)');
    expect(stateLine(one({ state: 'stopped' })).text).toBe('Stopped before it ended');
  });

  it('shortens its task to one line', () => {
    expect(shortTask('Find   why\nb1 failed.')).toBe('Find why b1 failed.');
    expect(shortTask('x'.repeat(100))).toBe(`${'x'.repeat(72)}…`);
  });
});

describe('a claim', () => {
  it('says why it is unverified, as the data says', () => {
    const read = (c: ReturnType<typeof claim>) => unverifiedWhy(delegationOf(tool(1, 'delegate', {}, { result: { results: [{ report: { answer: 'a', claims: [c] } }] } })).subagents[0].report!.claims[0]);
    expect(read(claim(false, [], 'it has no evidence'))).toBe('No proof in the record: no evidence was given.');
    expect(read(claim(false, [quote(4, 'step 4 doesn’t contain "x"')]))).toBe('No proof in the record: its quote was not found in the step named.');
    expect(read(claim(false, [quote(4), quote(9, 'there is no step 9')]))).toBe('No proof in the record: 1 of its 2 quotes was not found in the step named.');
  });

  it('links its step once the run of its branch is known', () => {
    const runs = runOfBranch([{ id: 'r 1', branches: [{ id: 'b1' }] }] as unknown as RunSummary[]);
    expect(stepPage({ branch: 'b1', step: 17, quote: '', problem: '' }, runs)).toBe('/runs/r%201/b1?step=17');
    expect(stepPage({ branch: 'b9', step: 17, quote: '', problem: '' }, runs)).toBeNull();
    expect(stepPage({ branch: 'b1', step: null, quote: '', problem: '' }, runs)).toBeNull();
    const report = { answer: '', claims: [{ claim: 'c', verified: true, problem: '', evidence: [{ branch: 'b2', step: 1, quote: '', problem: '' }, { branch: 'b1', step: 2, quote: '', problem: '' }] }], openQuestions: [] };
    expect(quotedBranches([one({ report }), one({})])).toEqual(['b1', 'b2']);
  });
});

describe('what a screen reader hears', () => {
  it('when one starts or ends, never each step', () => {
    const now = [one({ agent: 'a', state: 'working' }), one({ agent: 'b', state: 'failed' }), one({ agent: 'c', state: 'working' })];
    expect(news(['waiting', 'working', 'working'], now)).toBe('a started. b failed.');
    expect(news(['working', 'failed', 'working'], now)).toBe('');
  });
});

describe('a hand-over to the main model', () => {
  const notice = (id: number, text: string, error = false) => ({ id, kind: 'notice' as const, text, error, retry: false });
  const plan = (id: number) => ({ id, kind: 'plan' as const, tier: 'fast', model: 'haiku', read_first: [], router: 'r', seconds: 0.1 });
  const SWITCH = 'The fast model is having trouble with this (3 of its calls failed), so the answer goes on with the main model, claude-sonnet-5-5.';
  it('is told to the plan of its own answer only', () => {
    const items = [user(1), plan(2), notice(3, SWITCH), user(4), plan(5), notice(6, 'Anthropic is overloaded. Going on with OpenRouter instead.')];
    expect(switchedTo(items, 2)).toBe('claude-sonnet-5-5');
    expect(switchedTo(items, 5)).toBeNull();
    expect(switchedTo([plan(1), notice(2, 'Going on with the main model.')], 1)).toBe('');
    expect(switchedTo([plan(1), notice(2, SWITCH, true)], 1)).toBeNull();
  });
});
