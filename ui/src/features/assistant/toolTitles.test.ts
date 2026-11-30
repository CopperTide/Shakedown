import { describe, expect, it } from 'vitest';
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
    ['use_operation', op('experiments_list'), 'List experiments'],
    ['use_operation', op('experiments_deploy', { id: 'slip' }), 'Run experiment slip'],
    ['use_operation', op('some_new_thing'), 'Some new thing'],
    ['look_at_theMoon', {}, 'Look at the moon'],
    ['app_look', {}, 'Looked at the page'],
    ['app_open', { path: '/runs' }, 'Opened Runs'],
    ['app_open', { path: '/nowhere/x' }, 'Opened /nowhere/x'],
    ['app_act', { steps: [{ do: 'click', ref: 'e1' }, { do: 'fill', ref: 'e2', value: 'x' }] }, 'Use the page: 2 steps'],
    ['app_point', { note: 'Press Deploy to start it', wait: true }, 'Showed you “Press Deploy to start it”'],
    ['constructor', {}, 'Constructor'],
  ])('%s %j is "%s"', (name, input, title) => expect(toolTitle(tool(1, name, input))).toBe(title));

  it('says what it is doing while it runs, whatever the input', () => {
    expect(toolTitle(tool(1, 'runs_steps', { from: 1, to: 2 }, { state: 'running' }))).toBe('Reading steps 1 to 2');
    for (const input of [null, 'text', [], { from: {}, query: 4 }]) expect(toolTitle(tool(1, 'runs_steps', input))).toContain('Read');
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
  it('a group says what was read, how often, and what failed', () => {
    expect(groupTitle([tool(1, 'runs_list'), tool(2, 'runs_steps'), tool(3, 'docs_read', {}, { state: 'failed' })])).toBe('Read runs and docs · 3 calls, 1 failed');
  });
});
