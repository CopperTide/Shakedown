import { describe, expect, it } from 'vitest';
import type { Access } from '@/model/assistant';
import { NO_LIMIT, UNDO, askOf, diffLines } from './approvals';
import { changeLines } from './changes';
import { tool } from './testing';

const asked = (name: string, input: unknown, access: Access = 'spend', diff?: string) =>
  askOf(tool(1, name, input, { state: 'waiting', approval: { access, diff } }))!;

describe('what the person is asked', () => {
  it('a tested fix starts as many reruns without it as with it', () => {
    const ask = asked('test_fix', { branch: 'b', at_step: 15, runs: 2, why: 'It checks twice.', changes: { resolver: { model: 'm' } } });
    expect(ask.action).toBe('Start 4 reruns');
    expect(ask.facts).toEqual(['Why: It checks twice.', 'Starts 2 reruns with the fix and 2 without it from step 15', NO_LIMIT]);
    expect(ask.changes).toEqual([{ name: null, lines: [{ agent: 'resolver', what: 'model → m' }] }]);
    expect(asked('test_fix', {}).action).toBe('Start 4 reruns');
  });
  it('an experiment counts the unchanged team, and its limit holds for each run', () => {
    const ask = asked('experiments_start', { like: 'b', runs: 4, max_cost_usd: 0.5, variants: [{ name: 'Check', changes: {}, remove_agents: ['triage'], runner: 'chain' }, {}] });
    expect(ask.action).toBe('Start 12 runs');
    expect(ask.facts).toEqual(['Starts 12 runs: 4 each for 2 changed teams and the unchanged one', 'Spends at most $0.50 a run, $6.00 in total']);
    expect(ask.changes[0]).toEqual({ name: 'Check', lines: [{ agent: 'triage', what: 'leave out' }, { agent: 'Team', what: 'runs as chain' }] });
    expect(ask.changes[1].name).toBe('Variant 2');
    expect(asked('experiments_start', { variants: [{}] }).facts).toContain(NO_LIMIT);
  });
  it('a run and a rerun say what they start', () => {
    expect(asked('runs_start', { like: 'b', max_cost_usd: 2, without_disruptions: true })).toMatchObject({
      action: 'Start 1 run', facts: ['Starts 1 run of the same task', 'Leaves out its disruptions', 'Spends at most $2.00'],
    });
    expect(asked('runs_fork', { id: 'b', at_step: 3, remove_disruptions: ['late'] }).facts).toEqual(['Starts 1 rerun from step 3', 'Takes out: late', NO_LIMIT]);
  });
  it('an edit shows its diff, or else its input', () => {
    const input = { name: 'setups_put', arguments: { id: 'solo', body: {}, confirm: true } };
    expect(asked('use_operation', input, 'edit', '+a')).toMatchObject({ action: 'Apply', title: 'Change agent setup solo', diff: '+a', input: null });
    expect(asked('use_operation', input, 'edit').input).toEqual({ id: 'solo', body: {} });
  });
  it('a delete names what goes; anything more it was given is shown', () => {
    const del = (args: unknown) => asked('use_operation', { name: 'worlds_delete', arguments: args }, 'delete');
    expect(del({ id: 'mill', confirm: true })).toMatchObject({ action: 'Delete', title: 'Delete world mill', facts: ['Deletes mill', UNDO], input: null });
    expect(asked('use_operation', { name: 'runtimes_delete', arguments: { id: 'r' } }, 'delete').facts).toEqual(['Deletes r']);
    expect(del({ id: 'mill', path: 'a.csv' }).input).toEqual({ id: 'mill', path: 'a.csv' });
  });
  it('other spending says when there is no limit; an experiment file has its own', () => {
    expect(asked('use_operation', { name: 'questions_ask', arguments: { question: 'Why?' } })).toMatchObject({ facts: [NO_LIMIT], input: { question: 'Why?' } });
    expect(asked('use_operation', { name: 'experiments_deploy', arguments: { id: 'slip' } })).toMatchObject({ experiment: 'slip', facts: [] });
    expect(askOf(tool(1, 'runs_list'))).toBeNull();
  });
  it('survives an input of the wrong shape and an access it does not know', () => {
    for (const name of ['test_fix', 'runs_fork', 'runs_start', 'experiments_start', 'use_operation', 'something_else']) {
      for (const input of [null, 'x', [], { variants: 'x', changes: 3, runs: 'many' }]) expect(asked(name, input).action).toBeTruthy();
    }
    expect(asked('odd', { a: 1 }, 'publish' as Access).input).toEqual({ a: 1 });
  });
});

describe('changes as lines', () => {
  it('reads every field, the unknown ones too', () => {
    expect(changeLines({
      resolver: { add_to_prompt: 'Check first.', model: null },
      triage: { prompt: 'New', model: 'm', provider: 'openrouter', kind: 'open', read_only: true, tools: ['a', 'b'], temperature: 0 },
      writer: { read_only: false, tools: [] },
    })).toEqual([
      { agent: 'resolver', what: 'add to prompt', text: 'Check first.' },
      { agent: 'triage', what: 'replace the whole prompt with', text: 'New' },
      { agent: 'triage', what: 'model → m' }, { agent: 'triage', what: 'provider → openrouter' }, { agent: 'triage', what: 'kind → open' },
      { agent: 'triage', what: 'can only read' }, { agent: 'triage', what: 'tools → a, b' }, { agent: 'triage', what: 'temperature → 0' },
      { agent: 'writer', what: 'can write' }, { agent: 'writer', what: 'no tools' },
    ]);
    for (const odd of [null, undefined, 'x', 3, {}]) expect(changeLines(odd)).toEqual([]);
  });
});

describe('diffs', () => {
  it('tell added, removed and other lines apart, signs kept', () => {
    expect(diffLines('--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n+new\n same\n')).toEqual([
      { kind: 'hunk', text: '--- a/x' }, { kind: 'hunk', text: '+++ b/x' }, { kind: 'hunk', text: '@@ -1 +1 @@' },
      { kind: 'remove', text: '-old' }, { kind: 'add', text: '+new' }, { kind: 'same', text: ' same' },
    ]);
  });
});
