import { describe, expect, it } from 'vitest';
import type { ToolState } from '@/model/assistant';
import { groupTitle, mayChange, readsAbout, toolTitle } from './toolTitles';
import { tool } from './testing';

const op = (name: string, args: unknown = {}) => ({ name, arguments: args });

describe('titles', () => {
  it.each<[string, unknown, string]>([
    ['runs_list', {}, 'Listed runs'],
    ['runs_list', { status: 'failed', task: '27' }, 'Listed failed runs of task 27'],
    ['runs_steps', { id: 'b', from: 12, to: 20 }, 'Read steps 12 to 20'],
    ['runs_steps', { id: 'b', from: '17', to: 17, agent: 'resolver' }, 'Read step 17 of resolver'],
    ['runs_steps', { id: 'b', from: 30 }, 'Read the steps from 30 on'],
    ['runs_steps', { id: 'b' }, 'Read the steps of the run'],
    ['runs_state', { id: 'b' }, 'Read what a system held'],
    ['runs_find', { query: '#W71' }, 'Searched the run for “#W71”'],
    ['docs_search', { query: 'model keys' }, 'Searched the docs for “model keys”'],
    ['docs_read', { file: 'shakedown/docs/agents.md', from: 40, lines: 13 }, 'Read agents.md, lines 40 to 52'],
    ['wait_for_runs', { branches: ['a', 'b'] }, 'Waited for 2 runs'],
    ['find_operations', { query: 'change a setup' }, 'Looked up how to “change a setup”'],
    ['runs_fork', { id: 'b', at_step: 17 }, 'Rerun from step 17'],
    ['test_fix', { at_step: 15 }, 'Test a fix from step 15'],
    ['experiments_start', { variants: [{}, {}] }, 'Compare 2 changed teams'],
    ['use_operation', op('setups_put', { id: 'solo' }), 'Change agent setup solo'],
    ['use_operation', op('setups.put', { id: 'solo' }), 'Change agent setup solo'],
    ['use_operation', op('worlds_delete', { id: 'mill' }), 'Delete world mill'],
    ['use_operation', op('experiments_list'), 'Listed experiments'],
    ['use_operation', op('experiments_deploy', { id: 'slip' }), 'Run experiment slip'],
    ['use_operation', op('some_new_thing'), 'Some new thing'],
    ['look_at_theMoon', {}, 'Look at the moon'],
    ['app_look', {}, 'Looked at the page'],
    ['app_open', { path: '/runs' }, 'Opened Runs'],
    ['app_open', { path: '/nowhere/x' }, 'Opened /nowhere/x'],
    ['app_act', { steps: [{ do: 'click', ref: 'e1' }, { do: 'fill', ref: 'e2', value: 'x' }] }, 'Use the page: 2 steps'],
    ['app_point', { note: 'Press Deploy to start it', wait: true }, 'Showed “Press Deploy to start it”'],
    ['constructor', {}, 'Constructor'],
    ['use_operation', op('constructor'), 'Constructor'],
    ['load_skill', { name: 'diagnose-run' }, 'Loaded skill diagnose-run'],
    ['load_skill', { name: '/acme:refunds' }, 'Loaded skill acme:refunds'],
    ['load_skill', {}, 'Loaded a skill'],
    ['kit_save', { kind: 'skill', name: 'check-refunds', text: '…' }, 'Change skill check-refunds'],
    ['kit_save', { kind: 'agent', name: 'tracer', text: '…' }, 'Change subagent tracer'],
    ['kit_save', { kind: 'memory', text: 'Prefer cheap models.' }, 'Change the assistant’s memory'],
    ['kit_delete', { kind: 'agent', name: 'tracer' }, 'Delete subagent tracer'],
    // The core operations reach the page as tools of their own.
    ['project_status', {}, 'Read the project’s status'],
    ['worlds_get', { id: 'mill' }, 'Read world mill'],
    ['worlds_put', { id: 'mill', body: {} }, 'Change world mill'],
    ['scenarios_get', { id: 'late' }, 'Read scenario late'],
    ['scenarios_put', { id: 'late' }, 'Change scenario late'],
    ['setups_get', { id: 'solo' }, 'Read agent setup solo'],
    ['setups_put', { id: 'solo' }, 'Change agent setup solo'],
    ['experiments_get', { id: 'slip' }, 'Read experiment slip'],
    ['experiments_put', { id: 'slip' }, 'Change experiment slip'],
    ['experiments_deploy', { id: 'slip' }, 'Run experiment slip'],
    ['project_example', {}, 'Add the example'],
    ['project_import_git', { url: 'https://example.com/x.git' }, 'Checked a git repository'],
    ['project_import_git', { url: 'https://example.com/x.git', confirm: true }, 'Import from git'],
    ['runs_control', { id: 'b1', action: 'pause' }, 'Pause the run'],
    ['runs_control', { id: 'b1', action: 'resume' }, 'Resume the run'],
    ['runs_control', { id: 'b1', action: 'stop' }, 'Stop the run'],
    ['runs_control', { id: 'b1', action: 'toString' }, 'Steer the run'],
    ['use_operation', op('runs_control', { id: 'b1', action: 'stop' }), 'Stop the run'],
  ])('%s %j is "%s"', (name, input, title) => expect(toolTitle(tool(1, name, input))).toBe(title));

  it('says what it is doing while it runs, whatever the input', () => {
    expect(toolTitle(tool(1, 'runs_steps', { from: 1, to: 2 }, { state: 'running' }))).toBe('Reading steps 1 to 2');
    for (const input of [null, 'text', [], { from: {}, query: 4 }]) expect(toolTitle(tool(1, 'runs_steps', input))).toContain('Read');
  });
  const op2 = (name: string) => op(name, { id: 'x' });
  it.each<[string, unknown, string, string, string]>([
    ['runs_list', {}, 'List runs', 'Listing runs', 'Listed runs'],
    ['runs_overview', {}, 'Read the overview of the run', 'Reading the overview of the run', 'Read the overview of the run'],
    ['runs_find', { query: 'x' }, 'Search the run for “x”', 'Searching the run for “x”', 'Searched the run for “x”'],
    ['runs_compare', {}, 'Compare two runs', 'Comparing two runs', 'Compared two runs'],
    ['wait_for_runs', { branches: ['a'] }, 'Wait for 1 run', 'Waiting for 1 run', 'Waited for 1 run'],
    ['find_operations', { query: 'x' }, 'Look up how to “x”', 'Looking up how to “x”', 'Looked up how to “x”'],
    ['report_diagnosis', {}, 'Check the diagnosis', 'Checking the diagnosis', 'Checked the diagnosis'],
    ['app_look', {}, 'Look at the page', 'Looking at the page', 'Looked at the page'],
    ['app_open', { path: '/runs' }, 'Open Runs', 'Opening Runs', 'Opened Runs'],
    ['app_point', { note: 'Here' }, 'Show “Here”', 'Showing “Here”', 'Showed “Here”'],
    ['load_skill', { name: 'x' }, 'Load skill x', 'Loading skill x', 'Loaded skill x'],
    ['worlds_get', { id: 'x' }, 'Read world x', 'Reading world x', 'Read world x'],
    ['project_status', {}, 'Read the project’s status', 'Reading the project’s status', 'Read the project’s status'],
    ['use_operation', op('worlds_list'), 'List worlds', 'Listing worlds', 'Listed worlds'],
    ['use_operation', op2('worlds_dependents'), 'Check what uses world x', 'Checking what uses world x', 'Checked what uses world x'],
    ['use_operation', op('analytics_search'), 'Search the analytics', 'Searching the analytics', 'Searched the analytics'],
    ['use_operation', op('explore_query'), 'Query the results', 'Querying the results', 'Queried the results'],
    ['use_operation', op('explore_drill'), 'Look into the results', 'Looking into the results', 'Looked into the results'],
    ['project_import_git', {}, 'Check a git repository', 'Checking a git repository', 'Checked a git repository'],
  ])('%s %j never sounds done unless it is', (name, input, asks, doing, did) => {
    const said = (state: ToolState) => toolTitle(tool(1, name, input, { state }));
    expect([said('running'), said('done')]).toEqual([doing, did]);
    for (const state of ['waiting', 'failed', 'denied', 'stopped'] as const) expect(said(state)).toBe(asks);
  });
  it.each<[string, unknown, string]>([
    ['runs_start', {}, 'Start a run'], ['runs_fork', {}, 'Rerun'], ['test_fix', {}, 'Test a fix'], ['experiments_start', { name: 'x' }, 'Start experiment “x”'],
    ['app_act', { steps: [{}] }, 'Use the page: 1 step'], ['kit_save', { kind: 'memory' }, 'Change the assistant’s memory'],
    ['kit_delete', { kind: 'skill', name: 'x' }, 'Delete skill x'], ['runs_control', { id: 'b', action: 'stop' }, 'Stop the run'],
    ['setups_put', { id: 'x' }, 'Change agent setup x'], ['experiments_deploy', { id: 'x' }, 'Run experiment x'],
    ['project_example', {}, 'Add the example'], ['project_import_git', { confirm: true }, 'Import from git'],
  ])('%s %j is named by its action, whatever came of it', (name, input, title) => {
    for (const state of ['waiting', 'running', 'done', 'failed', 'denied', 'stopped'] as const) expect(toolTitle(tool(1, name, input, { state }))).toBe(title);
  });
  it('what starts from nothing is created, in every state; the memory is only ever changed', () => {
    const approval = { access: 'edit', diff: '@@ -0,0 +1 @@\n+a\n' } as const;
    for (const state of ['waiting', 'done', 'denied'] as const) {
      expect(toolTitle(tool(1, 'setups_put', { id: 'x' }, { state, approval }))).toBe('Create agent setup x');
      expect(toolTitle(tool(1, 'kit_save', { kind: 'skill', name: 'x' }, { state, approval }))).toBe('Create skill x');
      expect(toolTitle(tool(1, 'kit_save', { kind: 'memory' }, { state, approval }))).toBe('Change the assistant’s memory');
    }
  });
  it('an approved operation whose name is missing is still named by what it may do', () => {
    expect(toolTitle(tool(1, 'use_operation', { id: 'solo' }, { approval: { access: 'delete' } }))).toBe('Delete solo');
  });
});

describe('what a call does', () => {
  it('knows reads from changes, and treats what it does not know as a change', () => {
    expect(readsAbout(tool(1, 'use_operation', op('setups_get')))).toBe('the project');
    expect(readsAbout(tool(1, 'use_operation', op('setups_explode')))).toBeNull();
    expect(readsAbout(tool(1, 'use_operation', op('setups_get'), { approval: { access: 'edit' } }))).toBeNull();
    expect(mayChange(tool(1, 'use_operation', op('setups_put')))).toBe(true);
    expect(mayChange(tool(1, 'runs_list'))).toBe(false);
    expect(readsAbout(tool(1, 'app_look'))).toBe('the page');
    expect(readsAbout(tool(1, 'app_act'))).toBeNull();
  });
  it('a core operation called as its own tool reads or changes as it would through use_operation', () => {
    for (const name of ['project_status', 'worlds_get', 'setups_get', 'experiments_get']) expect(readsAbout(tool(1, name))).toBe('the project');
    for (const name of ['worlds_put', 'experiments_deploy', 'project_example', 'project_import_git', 'runs_control']) {
      expect(readsAbout(tool(1, name))).toBeNull();
      expect(mayChange(tool(1, name))).toBe(true);
    }
    expect(readsAbout(tool(1, 'worlds_get', {}, { approval: { access: 'edit' } }))).toBeNull();
    expect(readsAbout(tool(1, 'look_at_list'))).toBeNull();
  });
  it('loading a skill only reads; saving or deleting one changes the project', () => {
    expect(readsAbout(tool(1, 'load_skill', { name: 'x' }))).toBe('skills');
    expect(mayChange(tool(1, 'kit_save', { kind: 'skill' }))).toBe(true);
    expect(mayChange(tool(1, 'kit_delete', { kind: 'skill' }))).toBe(true);
  });
  it('a group says what was read, how often, and what failed', () => {
    expect(groupTitle([tool(1, 'runs_list'), tool(2, 'runs_steps'), tool(3, 'docs_read', {}, { state: 'failed' })])).toBe('Read runs and docs · 3 calls, 1 failed');
  });
});
