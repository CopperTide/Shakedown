import { describe, expect, it } from 'vitest';
import type { AssistantEvent, Item } from '@/model/assistant';
import { EMPTY, changedSomething, fromView, lastQuestion, parseEvent, reduce, waitingIn } from './events';
import { text, tool, user, view } from './testing';
import { mayChange } from './toolTitles';

const after = (...events: AssistantEvent[]) => events.reduce(reduce, EMPTY);

describe('the conversation from events', () => {
  it('a session replaces everything, as often as it comes', () => {
    const one = after({ type: 'session', ...view([user(1), text(2)]) }, { type: 'delta', id: 2, text: ' More.' });
    expect(reduce(one, { type: 'session', ...view([user(1)], { title: 'New' }) })).toMatchObject({ title: 'New', items: [user(1)] });
  });
  it('an item is added, then replaced by a newer one with its id', () => {
    const c = after({ type: 'item', item: tool(1, 'runs_list', {}, { state: 'running' }) }, { type: 'item', item: text(2) }, { type: 'item', item: tool(1, 'runs_list') });
    expect(c.items).toEqual([tool(1, 'runs_list'), text(2)]);
  });
  it('a delta grows its item and leaves the others as they are', () => {
    const before = after({ type: 'session', ...view([user(1), text(2, 'One'), text(3, 'Two')]) });
    const now = reduce(before, { type: 'delta', id: 3, text: ' more' });
    expect(now.items[2]).toEqual(text(3, 'Two more'));
    expect(now.items[0]).toBe(before.items[0]);
    expect(now.items[1]).toBe(before.items[1]);
  });
  it('a delta for anything without text changes nothing', () => {
    const before = after({ type: 'session', ...view([tool(1, 'runs_list')]) });
    expect(reduce(before, { type: 'delta', id: 1, text: 'x' }).items).toBe(before.items);
    expect(reduce(before, { type: 'delta', id: 9, text: 'x' }).items).toBe(before.items);
  });
  it('the state keeps the last usage when it names none', () => {
    const c = after({ type: 'session', ...view([]) }, { type: 'state', running: true, title: 'T' });
    expect(c).toMatchObject({ running: true, title: 'T', usage: view([]).usage });
  });
  it('items of unknown kinds and broken events are ignored', () => {
    expect(fromView(view([user(1), { id: 2, kind: 'hologram' } as unknown as Item])).items).toEqual([user(1)]);
    expect(parseEvent('{"type":"item","item":{"id":2,"kind":"hologram"}}')).toBeNull();
    for (const bad of ['', '{', 'null', '{"type":"delta","id":"1"}', '{"type":"session"}']) expect(parseEvent(bad)).toBeNull();
    expect(parseEvent('{"type":"delta","id":1,"text":"a"}')).toEqual({ type: 'delta', id: 1, text: 'a' });
  });
  it('keeps what waits for a tab: the whole list each time, from the session and from its own event', () => {
    const c = after({ type: 'session', ...view([], { ui: [{ call: 'c1', page: 'p1' }] }) });
    expect(c.ui).toEqual([{ call: 'c1', page: 'p1' }]);
    const event = parseEvent('{"type":"ui","requests":[{"call":7,"page":"p2"},{"call":"c3"},null,{"page":"p"}]}');
    expect(event).toEqual({ type: 'ui', requests: [{ call: '7', page: 'p2' }] });
    expect(reduce(c, event!).ui).toEqual([{ call: '7', page: 'p2' }]);
    expect(reduce(c, { type: 'ui', requests: [] }).ui).toEqual([]);
    expect(after({ type: 'session', ...view([]) }).ui).toEqual([]);
    expect(parseEvent('{"type":"ui"}')).toBeNull();
  });
  it('a call waits only while the answer runs; the last question is found', () => {
    const items = [user(1, 'first'), user(2, 'second'), tool(3, 'runs_fork', {}, { state: 'waiting' })];
    expect(waitingIn({ ...EMPTY, running: true, items })?.id).toBe(3);
    expect(waitingIn({ ...EMPTY, items })).toBeNull();
    expect(lastQuestion({ ...EMPTY, items })?.text).toBe('second');
  });
});

describe('what may have changed the project', () => {
  const edit = (state: 'running' | 'done') => tool(2, 'use_operation', { name: 'setups_put', arguments: {} }, { state, approval: { access: 'edit' } });
  const at = (...items: Item[]) => ({ ...EMPTY, items });
  it('is told once, when a call that changes something is done', () => {
    expect(changedSomething(at(edit('running')), at(edit('done')), mayChange)).toBe(true);
    expect(changedSomething(at(edit('done')), at(edit('done'), text(3)), mayChange)).toBe(false);
    expect(changedSomething(at(), at(tool(2, 'runs_list')), mayChange)).toBe(false);
  });
});
