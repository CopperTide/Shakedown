// A `delegate` call read field by field: rows while subagents work, results once they ended, and
// whatever an older or newer shaked sends.
import { describe, expect, it } from 'vitest';
import type { NoticeItem } from '@/model/assistant';
import {
  type Subagent, checkedText, delegationOf, doingText, hasSubagents, leftOutText, news, shortTask, stateLine, unverifiedWhy,
} from './delegation';
import { switchesAfter } from './events';
import { tool, user } from './testing';
import { toolTitle } from './toolTitles';

const TASKS = { tasks: [{ agent: 'trace-investigator', task: 'Why did b1 fail?' }, { agent: 'run-comparer', task: 'Compare b1 and b2.' }] };
const row = (agent: string, state: string, more = {}) => ({ agent, task: `Task of ${agent}`, state, steps: 3, cost_usd: 0.012, ...more });
const claim = (verified: boolean, evidence: unknown[], problem?: string) => ({ claim: 'The batch was released early.', verified, evidence, ...(problem ? { problem } : {}) });
const quote = (step: number, problem?: string) => ({ branch: 'b1', step, quote: 'release the batch now', ...(problem ? { problem } : {}) });
const one = (s: Partial<Subagent>): Subagent => ({
  agent: 'a', task: 't', state: 'working', steps: 0, cost: 0, doing: '', report: null, checked: null, limit: '', error: '', found: '', ...s,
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
    expect(stateLine(one({ state: 'reported', checked: { claims: 1, verified: 0 }, limit: 'time' }))).toEqual({ text: 'Reported · 0 of 1 claim checked · Ran out of time', tone: 'warn' });
    expect(stateLine(one({ state: 'reported', checked: { claims: 2, verified: 2 } }))).toEqual({ text: 'Reported · 2 of 2 claims checked', tone: 'quiet' });
    expect(stateLine(one({ state: 'reported', checked: { claims: 0, verified: 0 } })).text).toBe('Reported · no checked claims');
    expect(stateLine(one({ state: 'failed', limit: 'calls', error: 'its reply was cut off' }))).toEqual({ text: 'Used all its model calls · Its reply was cut off', tone: 'alarm' });
    expect(stateLine(one({ state: 'failed', limit: 'error', error: 'the provider couldn’t be reached' })).text).toBe('A model call failed · The provider couldn’t be reached');
    expect(stateLine(one({ state: 'failed' })).text).toBe('Ended without a report');
    expect(stateLine(one({ state: 'failed', limit: 'tokens' })).text).toBe('Reached a limit (tokens)');
    expect(stateLine(one({ state: 'stopped' })).text).toBe('Stopped before it ended');
  });

  it('takes its whole task from the call, and a row’s cut task only without one', () => {
    const rows = [row('trace-investigator', 'working', { task: `${'x'.repeat(200)}… (cut)` }), row('run-comparer', 'working', { task: `${'y'.repeat(200)}… (cut)` })];
    const tasks = delegationOf(tool(1, 'delegate', { tasks: [TASKS.tasks[0]] }, { state: 'running', subagents: rows as never })).subagents.map((s) => s.task);
    expect(tasks).toEqual(['Why did b1 fail?', `${'y'.repeat(200)}…`]);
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
    expect(read(claim(false, [quote(4, 'step 4 doesn’t contain "x"')]))).toBe('No proof in the record: its quote doesn’t hold.');
    expect(read(claim(false, [quote(4), quote(9, 'there is no step 9')]))).toBe('No proof in the record: 1 of its 2 quotes doesn’t hold.');
    // Quotes that are only ids all hold, and the claim's own problem says why it still isn't verified.
    const ids = 'its quotes are only fields with an id: quote what the step says too';
    expect(read(claim(false, [quote(4), quote(5)], ids))).toBe(`No proof in the record: ${ids}.`);
  });

  it('marks a quote that recurs, and a claim or quote that was shortened; older results have neither', () => {
    const c = { claim: 'c', verified: true, shortened: true,
      evidence: [{ ...quote(17), common: true, page: '/runs/r1/b1?step=17' }, { ...quote(18), shortened: true }, quote(19)],
      results: [{ experiment: 'e1', quote: 'q', common: true, shortened: 'yes' }] };
    const read = (x: unknown) => delegationOf(tool(1, 'delegate', {}, { result: { results: [{ report: { answer: 'a', claims: [x] } }] } })).subagents[0].report!.claims[0];
    const marked = read(c);
    expect(marked.shortened).toBe(true);
    expect(marked.verified).toBe(true);
    expect(marked.quotes.map((q) => [q.common, q.shortened])).toEqual([[true, false], [false, true], [false, false], [true, false]]);
    const old = read(claim(true, [quote(17)]));
    expect([old.shortened, old.quotes[0].common, old.quotes[0].shortened]).toEqual([false, false, false]);
  });

  it('takes its quotes from steps, the docs and results, each with the page shaked gave or its own problem', () => {
    const c = { claim: 'c', verified: false,
      evidence: [{ branch: 'b1', step: 17, quote: 'q', page: '/runs/r1/b1?step=17' }, { branch: 'b1', step: 3, quote: 'q', page: '//evil.test/x' }, { branch: 'b1', step: 4, quote: 'q', page: '/api/runs' }],
      docs: [{ file: 'shakedown/docs/a b.md', from: 4, to: 6, quote: 'q', page: 'anything' }, { file: 'x.md', from: 1, to: 2, quote: 'q', problem: 'lines 1 to 2 of x.md don’t contain "q"' }],
      results: [{ experiment: 'e1', quote: 'q', page: '/experiments/e1' }, { experiment: 'e2', quote: 'q', problem: 'too many experiments' }] };
    const [claim] = delegationOf(tool(1, 'delegate', {}, { result: { results: [{ report: { answer: 'a', claims: [c] } }] } })).subagents[0].report!.claims;
    expect(claim.quotes.map((q) => [q.source.kind, q.page, q.problem])).toEqual([
      ['step', '/runs/r1/b1?step=17', ''], ['step', null, ''], ['step', null, ''],
      ['docs', '/api/docs/read?file=shakedown%2Fdocs%2Fa%20b.md&from=4&lines=3', ''], ['docs', null, 'lines 1 to 2 of x.md don’t contain "q"'],
      ['results', '/experiments/e1', ''], ['results', null, 'too many experiments'],
    ]);
    expect(unverifiedWhy(claim)).toBe('No proof in the record: 2 of its 7 quotes don’t hold.');
  });
});

describe('what was checked', () => {
  const ended = (result: object) => delegationOf(tool(1, 'delegate', {}, { result: { results: [{ state: 'reported', ...result }] } })).subagents[0];

  it('says how many claims hold, in words, from shaked’s count or else the report’s own', () => {
    expect(checkedText({ claims: 3, verified: 2 })).toBe('2 of 3 claims checked: their quotes are in the record.');
    expect(checkedText({ claims: 3, verified: 1 })).toBe('1 of 3 claims checked: its quotes are in the record.');
    expect(checkedText({ claims: 2, verified: 0 })).toBe('0 of 2 claims checked: none has its quotes in the record.');
    expect(checkedText({ claims: 0, verified: 0 })).toBe('The answer has no checked claims.');
    expect(ended({ checked: { claims: 4, verified: 3 }, report: { answer: 'a', claims: [] } }).checked).toEqual({ claims: 4, verified: 3 });
    expect(ended({ report: { answer: 'a', claims: [claim(true, [quote(1)]), claim(false, [])] } }).checked).toEqual({ claims: 2, verified: 1 });
    expect(ended({ checked: { claims: 1, verified: 'x' } }).checked).toBeNull();
  });

  it('says what was left out to fit, and never a count it doesn’t have', () => {
    const r = (claims_left_out: unknown, open_questions_left_out: unknown) => ended({ report: { answer: 'a', claims_left_out, open_questions_left_out } }).report!;
    expect(leftOutText(r(2, 1))).toBe('2 more claims and 1 more open question were left out: the report was too long to send whole.');
    expect(leftOutText(r(1, undefined))).toBe('1 more claim was left out: the report was too long to send whole.');
    expect(leftOutText(r('lots', -1))).toBe('');
  });
});

describe('what a screen reader hears', () => {
  it('when one starts or ends, never each step', () => {
    const now = [one({ agent: 'a', state: 'working' }), one({ agent: 'b', state: 'failed' }), one({ agent: 'c', state: 'working' })];
    expect(news(['waiting', 'working', 'working'], now)).toBe('a started. b failed.');
    expect(news(['working', 'failed', 'working'], now)).toBe('');
  });
});

describe('a switch to another model', () => {
  const notice = (id: number, text: string, switched?: unknown) => ({ id, kind: 'notice' as const, text, error: false, retry: false, ...(switched ? { switched } : {}) }) as NoticeItem;
  const plan = (id: number) => ({ id, kind: 'plan' as const, tier: 'fast', model: 'haiku', read_first: [], router: 'r', seconds: 0.1 });
  const MAIN = { tier: 'main', model: 'anthropic:claude-sonnet-5-5' };
  const BACKUP = { tier: 'main', model: 'openrouter:anthropic/claude-sonnet-5-5' };
  it('is read from the notice’s field, in order, for the plan of its own answer only', () => {
    const items = [user(1), plan(2), notice(3, 'Escalated.', MAIN), notice(4, 'Anthropic is overloaded.', BACKUP), user(5), plan(6), notice(7, 'x', BACKUP)];
    expect(switchesAfter(items, 2)).toEqual([MAIN, BACKUP]);
    expect(switchesAfter(items, 6)).toEqual([BACKUP]);
  });

  it('is never guessed from the words of an older notice, nor taken from a field that is broken', () => {
    expect(switchesAfter([plan(1), notice(2, 'The answer goes on with the main model, claude-sonnet-5-5.')], 1)).toEqual([]);
    expect(switchesAfter([plan(1), notice(2, 'x', { tier: 'main' }), notice(3, 'x', { tier: '', model: 'm' })], 1)).toEqual([]);
  });
});
