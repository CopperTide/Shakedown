import { describe, expect, it } from 'vitest';
import type { Access } from '@/model/assistant';
import { CHECK_GIT, UNDO, UNSAVED_WARNING, askOf, diffLines } from './approvals';
import { changeLines } from './changes';
import { tool } from './testing';

const asked = (name: string, input: unknown, access: Access = 'spend', diff?: string, facts?: string[]) =>
  askOf(tool(1, name, input, { state: 'waiting', approval: { access, diff, facts } }))!;

describe('what the person is asked', () => {
  it('a tested fix starts as many reruns without it as with it', () => {
    const ask = asked('test_fix', { branch: 'b', at_step: 15, runs: 2, why: 'It checks twice.', changes: { resolver: { model: 'm' } } });
    expect(ask.action).toBe('Start 4 reruns');
    expect(ask.facts).toEqual(['Why: It checks twice.', 'Starts 2 reruns with the fix and 2 without it from step 15']);
    expect(ask.changes).toEqual([{ name: null, lines: [{ agent: 'resolver', what: 'model → m' }] }]);
    expect(asked('test_fix', {}).action).toBe('Start 4 reruns');
  });
  it('an experiment counts the unchanged team', () => {
    const ask = asked('experiments_start', { like: 'b', runs: 4, max_cost_usd: 0.5, variants: [{ name: 'Check', changes: {}, remove_agents: ['triage'], runner: 'chain' }, {}] });
    expect(ask.action).toBe('Start 12 runs');
    expect(ask.facts).toEqual(['Starts 12 runs: 4 each for 2 changed teams and the unchanged one']);
    expect(ask.changes[0]).toEqual({ name: 'Check', lines: [{ agent: 'triage', what: 'leave out' }, { agent: 'Team', what: 'runs as chain' }] });
    expect(ask.changes[1].name).toBe('Variant 2');
  });
  it('a run and a rerun say what they start', () => {
    expect(asked('runs_start', { like: 'b', max_cost_usd: 2, without_disruptions: true })).toMatchObject({
      action: 'Start 1 run', facts: ['Starts 1 run of the same task', 'Leaves out its disruptions'],
    });
    expect(asked('runs_fork', { id: 'b', at_step: 3, remove_disruptions: ['late'] }).facts).toEqual(['Starts 1 rerun from step 3', 'Takes out: late']);
  });
  it('an edit shows its diff, or else its input', () => {
    const input = { name: 'setups_put', arguments: { id: 'solo', body: {}, confirm: true } };
    expect(asked('use_operation', input, 'edit', '+a')).toMatchObject({ action: 'Apply', title: 'Change agent setup solo', diff: '+a', input: null });
    expect(asked('use_operation', input, 'edit').input).toEqual({ id: 'solo', body: {} });
    expect(asked('use_operation', input, 'edit', '@@ -0,0 +1,2 @@\n+a\n').title).toBe('Create agent setup solo');
    expect(asked('use_operation', input, 'edit', '@@ -1,2 +1,2 @@\n-a\n+b\n').title).toBe('Change agent setup solo');
  });
  it('a delete names what goes; anything more it was given is shown', () => {
    const del = (args: unknown) => asked('use_operation', { name: 'worlds_delete', arguments: args }, 'delete');
    expect(del({ id: 'mill', confirm: true })).toMatchObject({ action: 'Delete', title: 'Delete world mill', facts: ['Deletes mill', UNDO], input: null });
    expect(asked('use_operation', { name: 'runtimes_delete', arguments: { id: 'r' } }, 'delete').facts).toEqual(['Deletes r']);
    expect(del({ id: 'mill', path: 'a.csv' }).input).toEqual({ id: 'mill', path: 'a.csv' });
  });
  it('what shaked says it would use and spend is always there, and only that', () => {
    const facts = ['Uses the run of task 27', 'No spending limit set'];
    for (const name of ['test_fix', 'runs_fork', 'runs_start', 'experiments_start']) expect(asked(name, {}, 'spend', undefined, facts).facts.slice(-2)).toEqual(facts);
    expect(asked('use_operation', { name: 'experiments_deploy', arguments: { id: 'slip' } }, 'spend', undefined, facts)).toMatchObject({ action: 'Start its runs', facts, input: null });
    expect(asked('runs_start', { like: 'b', max_cost_usd: 2 }).facts.join()).not.toMatch(/limit|\$/);
  });
  it('a field the words don’t cover is shown', () => {
    expect(asked('runs_fork', { id: 'b', at_step: 3 }).input).toBeNull();
    expect(asked('runs_fork', { id: 'b', at_step: 3, restore: 'mixed' }).input).toEqual({ restore: 'mixed' });
  });
  it('other calls say what they do', () => {
    expect(asked('use_operation', { name: 'questions_ask', arguments: { question: 'Why?' } })).toMatchObject({ facts: ['It may cost money'], input: { question: 'Why?' } });
    expect(asked('use_operation', { name: 'worlds_data_delete', arguments: { id: 'mill', path: 'a.csv' } }, 'delete')).toMatchObject({ facts: ['Deletes a.csv from world mill'], input: null });
    const sent = asked('use_operation', { name: 'runs_export', arguments: { branch_id: 'b' } });
    expect(sent).toMatchObject({ action: 'Send', input: { branch_id: 'b' } });
    expect(sent.facts[0]).toContain('every observability target');
    expect(asked('use_operation', { name: 'setups_history', arguments: { id: 'a' } }, 'edit').action).toBe('Read');
    expect(askOf(tool(1, 'runs_list'))).toBeNull();
  });
  it('survives an input of the wrong shape and an access it does not know', () => {
    for (const name of ['test_fix', 'runs_fork', 'runs_start', 'experiments_start', 'use_operation', 'something_else']) {
      for (const input of [null, 'x', [], { variants: 'x', changes: 3, runs: 'many' }]) expect(asked(name, input).action).toBeTruthy();
    }
    expect(asked('odd', { a: 1 }, 'publish' as Access).input).toEqual({ a: 1 });
  });
});

describe('the kit and the core operations', () => {
  const NEW_FILE = '@@ -0,0 +1,3 @@\n+---\n+name: check-refunds\n+---\n';
  const fact = ['Writes assistant/skills/check-refunds/SKILL.md in the project'];

  it('saving a skill shows its diff and shaked’s fact, never the fingerprint it was checked against', () => {
    const input = { kind: 'skill', name: 'check-refunds', text: '---\nname: check-refunds\n---\n', seen: 'f00d' };
    expect(asked('kit_save', input, 'edit', NEW_FILE, fact)).toMatchObject({
      title: 'Create skill check-refunds', action: 'Save', facts: fact, diff: NEW_FILE, input: null,
    });
    expect(asked('kit_save', input, 'edit', '@@ -1 +1 @@\n-a\n+b\n', fact).title).toBe('Change skill check-refunds');
  });
  it('saving the memory shows what it would say from now on', () => {
    const memory = asked('kit_save', { kind: 'memory', text: 'Prefer cheap models.', version: 3 }, 'edit', '@@ -1 +1 @@\n-x\n+Prefer cheap models.\n', ['Changes what the assistant remembers for /home/me/shop']);
    expect(memory).toMatchObject({ title: 'Change the assistant’s memory', action: 'Save', input: null });
    expect(memory.facts).toEqual(['Changes what the assistant remembers for /home/me/shop']);
  });
  it('deleting a subagent shows its whole file going', () => {
    const diff = '@@ -1,2 +0,0 @@\n----\n-name: tracer\n';
    expect(asked('kit_delete', { kind: 'agent', name: 'tracer', seen: 'f00d' }, 'delete', diff, ['Deletes assistant/agents/tracer.md from the project'])).toMatchObject({
      access: 'delete', title: 'Delete subagent tracer', action: 'Delete', facts: ['Deletes assistant/agents/tracer.md from the project'], diff, input: null,
    });
  });
  it('a core operation called as its own tool asks as it does through use_operation', () => {
    expect(asked('setups_put', { id: 'solo', body: {} }, 'edit', '+a')).toMatchObject({ title: 'Change agent setup solo', action: 'Apply', input: null });
    expect(asked('worlds_put', { id: 'mill', body: {} }, 'edit', NEW_FILE).title).toBe('Create world mill');
    expect(asked('experiments_deploy', { id: 'slip' }, 'spend', undefined, ['Starts 6 runs'])).toMatchObject({ title: 'Run experiment slip', action: 'Start its runs', facts: ['Starts 6 runs'], input: null });
    expect(asked('project_import_git', { url: 'https://example.com/x.git', confirm: true }, 'edit')).toMatchObject({ title: 'Import from git', action: 'Import', input: { url: 'https://example.com/x.git' } });
  });
  it('steering a live run names what it does, and shaked names the run and its limit', () => {
    const facts = ['Stops, unscored, the run of task 27 by Solo (branch b1), which is running now', 'Its spending limit is $2.00 of model costs'];
    expect(asked('runs_control', { id: 'b1', action: 'stop' }, 'spend', undefined, facts)).toMatchObject({
      title: 'Stop the run', action: 'Stop the run', facts, input: null,
    });
    for (const input of [{ id: 'b1', action: 'pause', why: 'x' }, { branch: 'b1', action: 'pause' }]) expect(asked('runs_control', input).input).toEqual(input);
  });
  it('adding the example lists its items, and shows the key and model it was given', () => {
    const facts = ['Adds world order-desk (Order desk)'];
    expect(asked('project_example', { confirm: true }, 'edit', undefined, facts)).toMatchObject({ title: 'Add the example', action: 'Add', facts, input: null });
    expect(asked('project_example', { confirm: true, model: 'm' }, 'edit', undefined, facts).input).toEqual({ model: 'm' });
  });
  it('a page it asks to open is not opened yet', () => {
    expect(asked('app_open', { path: '/runs' }, 'app', undefined, ['Open the page /runs', UNSAVED_WARNING]).title).toBe('Open Runs');
  });
});

describe('importing from git', () => {
  const url = 'https://git.example/acme/shop.git';
  it('without confirm only checks the repository and shows what would come in', () => {
    for (const ask of [asked('project_import_git', { url }, 'edit'), asked('use_operation', { name: 'project_import_git', arguments: { url } }, 'edit')]) {
      expect(ask).toMatchObject({ title: 'Check a git repository', action: 'Check the repository' });
      expect(ask.facts).toEqual([CHECK_GIT]);
    }
  });
  it('only the confirmed call imports', () => {
    expect(asked('project_import_git', { url, confirm: true }, 'edit')).toMatchObject({ title: 'Import from git', action: 'Import', facts: [] });
  });
});

describe('using the page', () => {
  const steps = { steps: [{ do: 'click', ref: 'e3' }, { do: 'fill', ref: 'e4', value: 'x' }] };
  const facts = ['On the page /runs:', '1. Click the button "Delete" in "Refund task 27"', '2. Type "x" into the textbox "Note"'];

  it('lists each step as shaked says it, and acts by its number of steps', () => {
    const ask = asked('app_act', steps, 'app', undefined, facts);
    expect(ask).toMatchObject({ access: 'app', action: 'Do 2 steps', facts, input: null, warning: null });
    expect(asked('app_act', { steps: [steps.steps[0]] }, 'app', undefined, facts).action).toBe('Do it');
    expect(asked('app_open', { path: '/runs' }, 'app', undefined, ['Opens /runs']).action).toBe('Open the page');
  });
  it('warns of unsaved work apart from the steps, whether shaked or the page knows of it', () => {
    const warned = asked('app_open', { path: '/runs' }, 'app', undefined, ['Open the page /runs', UNSAVED_WARNING]);
    expect(warned).toMatchObject({ facts: ['Open the page /runs'], warning: UNSAVED_WARNING });
    const ask = askOf(tool(1, 'app_act', steps, { state: 'waiting', approval: { access: 'app', facts } }), true)!;
    expect(ask.warning).toBe(UNSAVED_WARNING);
    expect(asked('use_operation', { name: 'setups_put' }, 'edit').warning).toBeNull();
  });
  it('shows the input when shaked gave no steps', () => {
    expect(asked('app_act', steps, 'app').input).toEqual(steps);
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
