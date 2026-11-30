// @vitest-environment jsdom
// The open conversation: asking, following, deciding, and catching up after anything goes wrong.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { PROJECT_CHANGED } from '@/hooks/useProjectItems';
import type { Screen } from '@/model/assistant';
import { AssistantStore, GONE, LOST, isBusy } from './AssistantStore';
import { NOTHING } from './screen/buildScreen';
import { TAB } from './hands/tab';
import { KEYS } from './storage';
import { FakeStream, USAGE, mockApi, text, tool, user, view } from './testing';

const SCREEN: Screen = { ...NOTHING, path: '/runs/r/b' };
const S = '/api/assistant/sessions';
let frame: (() => void) | null = null;

/** Draws what came since the last frame. */
const draw = () => { const f = frame; frame = null; f?.(); };
const settle = () => vi.advanceTimersByTimeAsync(0);

beforeEach(() => {
  localStorage.clear();
  vi.useFakeTimers();
  vi.stubGlobal('requestAnimationFrame', (f: () => void) => { frame = f; return 1; });
  vi.stubGlobal('cancelAnimationFrame', () => { frame = null; });
});
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); });

/** A store showing conversation `s1` with `items`. */
function opened(items = [user(1), text(2)], more = {}) {
  localStorage.setItem(KEYS.session, 's1');
  const store = new AssistantStore();
  store.show(true);
  FakeStream.last.session(view(items, more));
  draw();
  return store;
}

describe('asking', () => {
  it('makes the conversation with its first question and shows the question at once', async () => {
    const calls = mockApi({ [`POST ${S}`]: view([]), [`POST ${S}/s1/messages`]: { running: true } });
    const store = new AssistantStore();
    store.show(true);
    expect(calls).toEqual([]);
    store.setDraft('Why?');
    const asked = store.ask(' Why? ', SCREEN, true);
    expect(store.get()).toMatchObject({ draft: '', sending: { text: 'Why?' } });
    expect(isBusy(store.get())).toBe(true);
    expect(await asked).toBe(true);
    expect(calls.map((c) => `${c.method} ${c.path}`)).toEqual([`POST ${S}`, `POST ${S}/s1/messages`]);
    // This tab's id goes along, so that only it does what the answer asks of a page.
    expect(calls[1].body).toEqual({ text: 'Why?', screen: SCREEN, page: TAB, shared: true });
    expect(localStorage.getItem(KEYS.session)).toBe('s1');
    FakeStream.last.session(view([]));
    FakeStream.last.send({ type: 'state', running: true, title: 'Why?' });
    draw();
    expect(store.get().sending).not.toBeNull();
    FakeStream.last.send({ type: 'item', item: user(1, 'Why?') });
    draw();
    expect(store.get()).toMatchObject({ sending: null, running: true, title: 'Why?' });
  });

  it('a failed question comes back, before what was typed since', async () => {
    mockApi({ [`POST ${S}/s1/messages`]: [409, { error: 'Still working on your last question.' }] });
    const store = opened();
    const asked = store.ask('Why?', SCREEN, true);
    store.setDraft('And then?');
    expect(await asked).toBe(false);
    expect(store.get()).toMatchObject({ draft: 'Why?\n\nAnd then?', error: 'Still working on your last question.', sending: null });
  });

  it('asks nothing empty, nothing while an answer runs, and one question at a time', async () => {
    const calls = mockApi({ [`POST ${S}/s1/messages`]: { running: true } });
    const store = opened();
    expect(await store.ask('  ', SCREEN)).toBe(false);
    const first = store.ask('One', SCREEN);
    expect(await store.ask('Two', SCREEN)).toBe(false);
    await first;
    expect(calls).toHaveLength(1);
  });

  it('an empty conversation that shaked forgot is made again', async () => {
    let n = 0;
    const calls = mockApi({
      [`POST ${S}`]: () => view([], { id: `s${++n}` }),
      [`POST ${S}/s1/messages`]: () => (n === 1 && calls.length > 2 ? [404, { error: 'no' }] : [500, { error: 'down' }]),
      [`POST ${S}/s2/messages`]: { running: true },
    });
    const store = new AssistantStore();
    expect(await store.ask('Why?', SCREEN)).toBe(false);
    expect(await store.ask('Why?', SCREEN)).toBe(true);
    expect(store.get()).toMatchObject({ id: 's2', error: null });
    expect(FakeStream.open.map((s) => s.url)).toEqual([`${S}/s2/events`]);
  });

  it('try again sends the last question', async () => {
    const calls = mockApi({ [`POST ${S}/s1/messages`]: { running: true } });
    await opened([user(1, 'One'), user(2, 'Two')]).retry(SCREEN);
    expect(calls.at(-1)?.body).toEqual({ text: 'Two', screen: SCREEN, page: TAB, shared: true });
  });
});

describe('following', () => {
  it('draws the events of a frame at once', () => {
    mockApi({});
    const store = opened([user(1), text(2, '')], { running: true });
    const drawn = vi.fn();
    store.subscribe(drawn);
    for (const piece of ['Be', 'cau', 'se']) FakeStream.last.send({ type: 'delta', id: 2, text: piece });
    expect(drawn).not.toHaveBeenCalled();
    draw();
    expect(drawn).toHaveBeenCalledTimes(1);
    expect(store.get().items[1]).toEqual(text(2, 'Because'));
  });

  it('keeps a connection only while the panel is open or an answer runs', () => {
    mockApi({});
    const store = opened([user(1)], { running: true });
    store.show(false);
    expect(FakeStream.open).toHaveLength(1);
    FakeStream.last.send({ type: 'state', running: false, title: 'T' });
    draw();
    expect(FakeStream.open).toHaveLength(0);
    store.show(true);
    expect(FakeStream.open).toHaveLength(1);
  });

  it('events that came just before the panel closed still count', () => {
    mockApi({});
    const store = opened([user(1)]);
    FakeStream.last.send({ type: 'state', running: true, title: 'T' });
    store.show(false);
    expect(store.get().running).toBe(true);
    expect(FakeStream.open).toHaveLength(1);
  });

  it('a hidden tab lets go of an idle conversation, and catches up', () => {
    mockApi({});
    const store = opened();
    const hidden = vi.spyOn(document, 'hidden', 'get').mockReturnValue(true);
    store.visibilityChanged();
    expect(FakeStream.open).toHaveLength(0);
    hidden.mockRestore();
    store.visibilityChanged();
    expect(FakeStream.open).toHaveLength(1);
  });

  it('after a reload with the panel closed, follows an answer that still runs', async () => {
    mockApi({ [`GET ${S}/s1`]: view([tool(1, 'runs_fork', {}, { state: 'waiting' })], { running: true }) });
    localStorage.setItem(KEYS.session, 's1');
    const store = new AssistantStore();
    store.show(false);
    expect(FakeStream.open).toHaveLength(0);
    await store.resume();
    expect(store.get()).toMatchObject({ running: true, loading: false });
    expect(FakeStream.open).toHaveLength(1);
  });

  it('a lost connection shows, and the next whole conversation clears it', () => {
    mockApi({});
    const store = opened();
    FakeStream.last.fail(false);
    expect(store.get().lost).toBe(true);
    FakeStream.last.session(view([user(1), text(2), text(3)]));
    draw();
    expect(store.get()).toMatchObject({ lost: false, items: [{ id: 1 }, { id: 2 }, { id: 3 }] });
  });

  it('when the browser gives up, it connects again', async () => {
    let up = false;
    mockApi({ [`GET ${S}/s1`]: () => (up ? view([]) : [502, { error: 'bad gateway' }]) });
    opened();
    const before = FakeStream.all.length;
    FakeStream.last.fail(true);
    await vi.advanceTimersByTimeAsync(1000);
    expect(FakeStream.all).toHaveLength(before);
    up = true;
    await vi.advanceTimersByTimeAsync(2000);
    expect(FakeStream.all).toHaveLength(before + 1);
  });

  it('a conversation that is gone makes room for a new one, and keeps what was typed', async () => {
    mockApi({ [`GET ${S}/s1`]: [404, { error: 'no' }] });
    const store = opened();
    store.setDraft('My next question');
    FakeStream.last.fail(true);
    await vi.advanceTimersByTimeAsync(1000);
    expect(store.get()).toMatchObject({ id: null, items: [], error: GONE, draft: 'My next question', away: [] });
    expect(localStorage.getItem(KEYS.session)).toBeNull();
  });

  it('a question shaked lost when it stopped comes back', async () => {
    mockApi({ [`POST ${S}/s1/messages`]: { running: true } });
    const store = opened([user(1)]);
    await store.ask('Two', SCREEN, true);
    FakeStream.last.session(view([user(1)])); // As things were before the question: says nothing yet.
    draw();
    expect(store.get().sending).not.toBeNull();
    FakeStream.last.fail(false);
    FakeStream.last.session(view([user(1)]));
    draw();
    expect(store.get()).toMatchObject({ sending: null, error: LOST, draft: 'Two' });
  });

  it('tells the pages once when a call changed something, and not on loading', () => {
    mockApi({});
    const heard = vi.fn();
    window.addEventListener(PROJECT_CHANGED, heard);
    const edit = (state: 'running' | 'done') => tool(2, 'use_operation', { name: 'setups_put' }, { state });
    opened([user(1), edit('done')]);
    expect(heard).not.toHaveBeenCalled();
    FakeStream.last.session(view([user(1), edit('running')], { running: true }));
    draw();
    FakeStream.last.send({ type: 'item', item: edit('done') });
    draw();
    expect(heard).toHaveBeenCalledTimes(1);
    window.removeEventListener(PROJECT_CHANGED, heard);
  });
});

describe('deciding and stopping', () => {
  const waiting = [user(1), tool(2, 'runs_fork', {}, { state: 'waiting', approval: { access: 'spend' } })];

  it('sends one decision, and is settled by the stream', async () => {
    const calls = mockApi({ [`POST ${S}/s1/decisions`]: { decided: true } });
    const store = opened(waiting, { running: true });
    const first = store.decide(2, false, ' Use fewer ');
    void store.decide(2, true);
    await first;
    expect(calls.map((c) => c.body)).toEqual([{ item: 2, allow: false, note: 'Use fewer' }]);
    expect(store.get().decided.has(2)).toBe(true);
    FakeStream.last.send({ type: 'item', item: { ...waiting[1], state: 'denied' } as never });
    draw();
    expect(store.get().decided.size).toBe(0);
  });

  it('one that was already made stays closed and reads the conversation again', async () => {
    mockApi({ [`POST ${S}/s1/decisions`]: [409, { error: 'This was already decided.' }] });
    const store = opened(waiting, { running: true });
    const before = FakeStream.all.length;
    await expect(store.decide(2, true)).rejects.toThrow('already decided');
    expect(store.get().decided.has(2)).toBe(true);
    expect(FakeStream.all).toHaveLength(before + 1);
    expect(FakeStream.open).toHaveLength(1);
  });

  it('one that never arrived can be made again', async () => {
    mockApi({ [`POST ${S}/s1/decisions`]: new Error('network down') });
    const store = opened(waiting, { running: true });
    await expect(store.decide(2, true)).rejects.toThrow('network down');
    expect(store.get().decided.size).toBe(0);
  });

  it('an answer stopped before its question was kept doesn’t leave the panel busy', async () => {
    mockApi({ [`POST ${S}/s1/messages`]: { running: true } });
    const store = opened([user(1), text(2)]);
    await store.ask('And now?', SCREEN);
    expect(isBusy(store.get())).toBe(true);
    const end = { id: 3, kind: 'end', end: 'stopped', usage: USAGE, helpers: USAGE, seconds: 1 } as const;
    FakeStream.last.send({ type: 'item', item: end });
    FakeStream.last.send({ type: 'state', running: false, title: 'A chat', usage: USAGE });
    draw();
    expect(isBusy(store.get())).toBe(false);
  });

  it('stops once, until the answer has ended', async () => {
    const calls = mockApi({ [`POST ${S}/s1/stop`]: { stopped: true } });
    const store = opened([user(1)], { running: true });
    await store.stop();
    await store.stop();
    expect(calls).toHaveLength(1);
    FakeStream.last.send({ type: 'state', running: false, title: 'T' });
    draw();
    expect(store.get().stopping).toBe(false);
  });
});

describe('several conversations', () => {
  it('one left while its first question was being sent is watched too', async () => {
    let made!: (v: unknown) => void;
    mockApi({ [`POST ${S}`]: () => new Promise((r) => { made = r; }), [`POST ${S}/s1/messages`]: { running: true }, [`GET ${S}/s1`]: view([tool(1, 'runs_fork', {}, { state: 'waiting' })], { running: true }) });
    const store = new AssistantStore();
    void store.ask('Why?', SCREEN);
    await settle();
    store.start(null);
    made(view([]));
    await settle();
    expect(store.get()).toMatchObject({ id: null, away: [{ id: 's1', title: 'Why?', waiting: false }] });
    await vi.advanceTimersByTimeAsync(3000);
    expect(store.get().away[0].waiting).toBe(true);
    store.start('s1');
  });

  it('a change an answer makes after the person left still reaches the pages, once', async () => {
    const changed = vi.fn();
    window.addEventListener(PROJECT_CHANGED, changed);
    const edit = (state: 'running' | 'done') => tool(2, 'use_operation', { name: 'setups_put' }, { state });
    let now = view([user(1), edit('running')], { running: true });
    mockApi({ [`GET ${S}/s1`]: () => now });
    const store = opened([user(1), edit('running')], { running: true });
    store.start(null);
    await vi.advanceTimersByTimeAsync(3000);
    expect(changed).not.toHaveBeenCalled();
    now = view([user(1), edit('done')]);
    await vi.advanceTimersByTimeAsync(6000);
    expect(changed).toHaveBeenCalledTimes(1);
    window.removeEventListener(PROJECT_CHANGED, changed);
  });

  it('one left while it works is still watched for a decision, until it ends', async () => {
    let now = view([tool(1, 'runs_fork', {}, { state: 'waiting' })], { running: true, title: 'Long one' });
    mockApi({ [`GET ${S}/s1`]: () => now });
    const store = opened([user(1)], { running: true, title: 'Long one' });
    store.start(null);
    expect(store.get()).toMatchObject({ id: null, items: [], running: false, away: [{ id: 's1', title: 'Long one', waiting: false }] });
    expect(FakeStream.open).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(3000);
    expect(store.get().away).toEqual([{ id: 's1', title: 'Long one', waiting: true, ui: [] }]);
    now = view([]);
    await vi.advanceTimersByTimeAsync(3000);
    expect(store.get().away).toEqual([]);
    expect(vi.getTimerCount()).toBe(0);
  });

  it('opening it again follows it, and deleting the open one starts a new one', async () => {
    mockApi({ [`DELETE ${S}/s1`]: { deleted: 's1' } });
    const store = opened([user(1)], { running: true });
    store.start('s2');
    store.start('s1');
    expect(store.get()).toMatchObject({ id: 's1', away: [], loading: true });
    FakeStream.last.session(view([user(1)]));
    draw();
    await store.remove('s1');
    expect(store.get()).toMatchObject({ id: null, items: [], away: [] });
  });

  it('a late event of the one before is dropped', () => {
    mockApi({});
    const store = opened([user(1)]);
    const old = FakeStream.last;
    store.start('s2');
    old.session(view([user(1), text(2)]));
    draw();
    expect(store.get().items).toEqual([]);
  });
});

it('survives a browser without storage', async () => {
  vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => { throw new Error('blocked'); });
  mockApi({});
  expect(new AssistantStore().get().id).toBeNull();
  vi.restoreAllMocks();
  await settle();
});
