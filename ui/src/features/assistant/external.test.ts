// Calls to tool servers: their titles in every state, the card that asks with all the arguments,
// and a call whose outcome is unknown.
import { describe, expect, it } from 'vitest';
import type { Item, ToolState } from '@/model/assistant';
import { LEAVES, askOf } from './approvals';
import { answerOf, foundOf, outcomeUnknown, unknownSinceAsked } from './external';
import { tool, user } from './testing';
import { mayChange, readsAbout, toolTitle } from './toolTitles';

const STATES: ToolState[] = ['waiting', 'running', 'done', 'failed', 'denied', 'stopped'];
const LOST = 'The connection to github was lost during the call (the answer broke off). Whether the tool did anything is unknown, and it was not called again.';
const ARGS = { title: 'Batch released early', body: 'x'.repeat(5000), labels: ['bug'] };
const FACTS = ['Calls the tool create_issue of the tool server github (https://api.example.com/mcp)', `Sends these arguments: ${JSON.stringify(ARGS)}`];
const call = (more = {}) => tool(1, 'tools_call', { server: 'github', tool: 'create_issue', arguments: ARGS, version: 3 }, more);

describe('titles', () => {
  it('a search for tools says how far it is', () => {
    const titles = STATES.map((state) => toolTitle(tool(1, 'tools_find', { query: 'open an issue' }, { state })));
    expect(titles).toEqual(['Look up tools for “open an issue”', 'Looking up tools for “open an issue”', 'Looked up tools for “open an issue”',
      'Look up tools for “open an issue”', 'Look up tools for “open an issue”', 'Look up tools for “open an issue”']);
    expect(toolTitle(tool(1, 'tools_find', { server: 'linear' }))).toBe('Looked up tools of linear');
    expect(toolTitle(tool(1, 'tools_find', {}, { state: 'running' }))).toBe('Looking up tools');
  });

  it('a call is named by what it does, whatever came of it', () => {
    for (const state of STATES) expect(toolTitle(call({ state }))).toBe('Call create_issue on github');
    expect(toolTitle(tool(1, 'tools_call', {}))).toBe('Call a tool');
    expect(readsAbout(tool(1, 'tools_find', {}))).toBe('tool servers');
    expect(mayChange(call())).toBe(true);
    expect(mayChange(call({ approval: undefined, state: 'failed' }))).toBe(true);
  });
});

describe('the card', () => {
  it('names the server, its address and the tool, and shows every argument as it is sent', () => {
    const ask = askOf(call({ state: 'waiting', approval: { access: 'external', facts: FACTS } }))!;
    expect(ask.access).toBe('external');
    expect(ask.title).toBe('Call create_issue on github');
    expect(ask.action).toBe('Send to github');
    expect(ask.facts).toEqual([FACTS[0], LEAVES]);
    expect(ask.sends).toBe(JSON.stringify(ARGS, null, 2));
    expect(ask.sends).toContain('x'.repeat(5000));
    expect(ask.input).toBeNull();
  });

  it('keeps shaked’s words when the arguments are missing', () => {
    const ask = askOf(tool(1, 'tools_call', { server: 'github', tool: 't' }, { state: 'waiting', approval: { access: 'external', facts: ['Sends these arguments: {}'] } }))!;
    expect(ask.sends).toBeNull();
    expect(ask.facts).toContain('Sends these arguments: {}');
  });
});

describe('results', () => {
  it('a lost call is unknown, not a plain failure; any other is what it is', () => {
    expect(outcomeUnknown(call({ state: 'failed', result: LOST }))).toBe(true);
    expect(outcomeUnknown(call({ state: 'failed', result: 'Nothing was sent to github: it can’t be reached.' }))).toBe(false);
    expect(outcomeUnknown(call({ state: 'done', result: { server: 'github', tool: 'x', text: 'is unknown' } }))).toBe(false);
    expect(outcomeUnknown(tool(1, 'runs_find', {}, { state: 'failed', result: LOST }))).toBe(false);
  });

  it('only an unknown outcome since the last question counts', () => {
    const lost = call({ id: 2, state: 'failed', result: LOST });
    expect(unknownSinceAsked([user(1), lost])).toBe(true);
    expect(unknownSinceAsked([user(1), lost, user(3)] as Item[])).toBe(false);
  });

  it('reads answers and found tools, field by field', () => {
    expect(answerOf({ server: 'g', tool: 't', text: 'hi' })).toEqual({ server: 'g', tool: 't', text: 'hi' });
    expect(answerOf('an error')).toBeNull();
    expect(foundOf({ tools: [], none: 'No tool server is connected.' })).toEqual({ tools: [], more: [], problems: [], none: 'No tool server is connected.' });
    expect(foundOf({ tools: [{ server: 'g', tool: 't' }], problems: [{ server: 'f', left_out: ['a', 'b'] }] })?.problems).toEqual([{ server: 'f', text: 'a\nb' }]);
    expect(foundOf('cut')).toBeNull();
  });
});
