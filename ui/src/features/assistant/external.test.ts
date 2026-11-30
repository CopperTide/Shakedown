// Calls to tool servers: their titles in every state, the card that asks with all the arguments,
// and a call whose outcome is unknown.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import type { Item, ToolItem, ToolState } from '@/model/assistant';
import { LEAVES, NO_ARGUMENTS, askOf } from './approvals';
import { answerOf, argumentsOf, foundOf, outcomeUnknown, strictArgumentsOf, unknownSinceAsked } from './external';
import { tool, user } from './testing';
import { mayChange, readsAbout, toolTitle } from './toolTitles';

const STATES: ToolState[] = ['waiting', 'running', 'done', 'failed', 'denied', 'stopped'];
const LOST = 'No answer of github’s own came to the call (the stream broke off). Whether the tool did anything is unknown, and it was not called again.';
const ARGS = { title: 'Batch released early', body: 'x'.repeat(5000), labels: ['bug'] };
const FACTS = ['Calls the tool create_issue of the tool server github (https://api.example.com/mcp)', `Sends these arguments: ${JSON.stringify(ARGS)}`];
const call = (more = {}) => tool(1, 'tools_call', { server: 'github', tool: 'create_issue', arguments: ARGS, id: 'srv-1', version: 3 }, more);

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
  it('names the server, its address and the tool, and shows the arguments whole, as shaked’s fact shows them', () => {
    const ask = askOf(call({ state: 'waiting', approval: { access: 'external', facts: FACTS } }))!;
    expect(ask.access).toBe('external');
    expect(ask.title).toBe('Call create_issue on github');
    expect(ask.action).toBe('Send to github');
    expect(ask.facts).toEqual([FACTS[0], LEAVES]);
    expect(ask.sends).toBe(FACTS[1].slice('Sends these arguments: '.length));
    expect(ask.sends).toContain('x'.repeat(5000));
    expect(ask.input).toBeNull();
  });

  it('never draws the raw arguments: what differs from the fact isn’t shown', () => {
    const facts = [FACTS[0], 'Sends these arguments: {"title":"\\u200bhi"}'];
    const ask = askOf(tool(1, 'tools_call', { server: 'github', tool: 't', arguments: { title: 'other' } }, { state: 'waiting', approval: { access: 'external', facts } }))!;
    expect(ask.sends).toBe('{"title":"\\u200bhi"}');
    expect(JSON.stringify(ask)).not.toContain('other');
  });

  it('without the arguments in a field or a fact, says they can’t be shown, shows none and offers no Send', () => {
    const ask = askOf(call({ state: 'waiting', approval: { access: 'external', facts: [FACTS[0]] } }))!;
    expect(ask.sends).toBeNull();
    expect(ask.action).toBeNull();
    expect(ask.facts).toEqual([FACTS[0], NO_ARGUMENTS, LEAVES]);
    expect(JSON.stringify(ask)).not.toContain('Batch released early');
  });

  it('reads the arguments from their own fields, as shaked writes them (tools-call.fixture.json, written by external.rs)', () => {
    const items = JSON.parse(readFileSync(new URL('./tools-call.fixture.json', import.meta.url), 'utf8')) as ToolItem[];
    expect(items.length).toBe(2);
    for (const item of items) {
      const ask = askOf(item)!;
      expect(ask.sends).toBe(item.approval?.arguments);
      expect(ask.strict).toBe(item.approval?.strict_arguments ?? null);
      expect(ask.action).toBe('Send to mail');
      expect(ask.facts).toEqual([item.approval!.facts![0], LEAVES]);
    }
    expect(askOf(items[1])!.strict).toContain('\\u05e9');
  });

  it('a field wins over the fact, which only calls saved before the fields need', () => {
    const approval = { access: 'external' as const, facts: [FACTS[0], 'Sends these arguments: {"old":1}'], arguments: '{"new":1}' };
    const ask = askOf(call({ state: 'waiting', approval }))!;
    expect(ask.sends).toBe('{"new":1}');
    expect(ask.strict).toBeNull();
    expect(argumentsOf(call({ state: 'done', approval: { access: 'external', facts: FACTS } }))).toBe(JSON.stringify(ARGS));
  });

  it('a third fact, the arguments with every right-to-left letter escaped, is shown whole beside them, never as a plain fact', () => {
    const strict = `{"note":"${'\\u05e9\\u05dc\\u05d5\\u05dd '.repeat(500)}2"}`;
    const facts = [...FACTS, `The same arguments with every right-to-left letter escaped: ${strict}`];
    const ask = askOf(call({ state: 'waiting', approval: { access: 'external', facts } }))!;
    expect(ask.strict).toBe(strict);
    expect(ask.sends).toBe(JSON.stringify(ARGS));
    expect(ask.facts).toEqual([FACTS[0], LEAVES]);
    expect(strictArgumentsOf(call({ state: 'done', approval: { access: 'external', facts } }))).toBe(strict);
  });

  it('without the third fact, as for a call saved before it, nothing more is shown', () => {
    const ask = askOf(call({ state: 'waiting', approval: { access: 'external', facts: FACTS } }))!;
    expect(ask.strict).toBeNull();
    expect(strictArgumentsOf(call({ state: 'done' }))).toBeNull();
  });

  it('the arguments come only from the fact, also after the decision', () => {
    expect(argumentsOf(call({ state: 'done', approval: { access: 'external', facts: FACTS } }))).toBe(JSON.stringify(ARGS));
    expect(argumentsOf(call({ state: 'failed' }))).toBeNull();
  });
});

describe('results', () => {
  it('the outcome is unknown when shaked says so, for any tool; its words are never guessed from', () => {
    expect(outcomeUnknown(call({ state: 'failed', result: LOST, outcome: 'unknown' }))).toBe(true);
    expect(outcomeUnknown(tool(1, 'runs_start', {}, { state: 'stopped', outcome: 'unknown' }))).toBe(true);
    expect(outcomeUnknown(call({ state: 'failed', result: LOST }))).toBe(false);
    expect(outcomeUnknown(call({ state: 'done', result: { server: 'github', tool: 'x', text: 'is unknown' } }))).toBe(false);
  });

  it('only an unknown outcome since the last question counts', () => {
    const lost = call({ id: 2, state: 'failed', result: LOST, outcome: 'unknown' });
    expect(unknownSinceAsked([user(1), lost])).toBe(true);
    expect(unknownSinceAsked([user(1), lost, user(3)] as Item[])).toBe(false);
    expect(unknownSinceAsked([user(1), call({ id: 2, state: 'failed', result: LOST })])).toBe(false);
  });

  it('reads answers and found tools, field by field', () => {
    expect(answerOf({ server: 'g', tool: 't', text: 'hi' })).toEqual({ server: 'g', tool: 't', text: 'hi' });
    expect(answerOf('an error')).toBeNull();
    expect(foundOf({ tools: [], none: 'No tool server is connected.' })).toEqual({ tools: [], more: [], problems: [], none: 'No tool server is connected.' });
    expect(foundOf({ tools: [{ server: 'g', tool: 't' }], problems: [{ server: 'f', left_out: ['a', 'b'] }] })?.problems).toEqual([{ server: 'f', text: 'a\nb' }]);
    expect(foundOf('cut')).toBeNull();
  });
});
