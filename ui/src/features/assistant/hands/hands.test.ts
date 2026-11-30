// @vitest-environment jsdom
// This tab's hands over the real API calls: each request taken once, done, and its result sent until
// shaked has it; another tab's left alone; a withdrawn one stopped; an unload still answered.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { reportOnScreen } from '@/hooks/useOnScreen';
import type { UiRequest } from '@/model/assistant';
import { mockApi } from '../testing';
import { MAX_STEPS, STEPS_SETTLE_MS, STOPPED } from './act';
import { type Around, BUSY, Hands, LEFT, RESULT_FIRST_WAIT, type Source } from './Hands';
import { MAY_BE_LOADING, look } from './look';
import { getMarks } from './marks';
import { NOT_APP_PATH, NOT_PRESSED, NOT_SHARED, NO_PATH, ONLY_THE_PAGE, UNKNOWN, WOULD_LOSE, answerNote } from './perform';
import { SETTLE_MAX_MS } from './settle';
import { setNavigate, setPlace } from './where';

const S = '/api/assistant/sessions/s1/ui';
const ME = 'tab-1';
let shared = true;
let around: Around & { begun: number; ended: number; stopped: string[] };
let opened: string[] = [];

beforeEach(() => {
  vi.useFakeTimers();
  shared = true;
  opened = [];
  setPlace('/runs', '');
  setNavigate((path) => { opened.push(path); setPlace(path.split('?')[0], ''); });
  document.body.innerHTML = '<h1>Runs</h1><button>Deploy</button>';
  around = { begun: 0, ended: 0, stopped: [], begin: () => { around.begun++; return false; }, end: () => { around.ended++; }, stopAnswer: (s) => around.stopped.push(s) };
});
afterEach(() => { answerNote(false); reportOnScreen('draft', null); vi.useRealTimers(); vi.unstubAllGlobals(); setNavigate(null); });

const source = (ui: UiRequest[], running = true): Source[] => [{ session: 's1', running, ui }];
const mine = (call: string): UiRequest => ({ call, page: ME });
const hands = () => new Hands(ME, () => shared, around);
/** Lets the work go on: requests, settling and retries. */
const later = (ms = SETTLE_MAX_MS) => vi.advanceTimersByTimeAsync(ms);
const posted = (calls: { method: string; path: string }[]) => calls.filter((c) => c.method === 'POST').map((c) => c.path);

describe('a request', () => {
  it('is taken once, by the tab that asked, and its result sent', async () => {
    const calls = mockApi({ [`POST ${S}/c1/take`]: { do: { look: {} }, agreed: false, warned: false }, [`POST ${S}/c1`]: {} });
    const h = hands();
    h.update(source([{ call: 'c0', page: 'tab-2' }, mine('c1')]));
    await later();
    expect(posted(calls)).toEqual([`${S}/c1/take`, `${S}/c1`]);
    expect(calls[0].body).toEqual({ page: ME });
    expect(calls[1].body).toMatchObject({ page: ME, result: { look: { path: '/runs', title: 'Runs' } } });
    // A reconnect lists it again until shaked has the result: it is never taken twice.
    h.update(source([{ call: 'c0', page: 'tab-2' }, mine('c1')]));
    await later();
    expect(posted(calls)).toHaveLength(2);
    expect(around).toMatchObject({ begun: 1, ended: 1 });
  });
  it('that another tab or an earlier try took is left alone', async () => {
    const calls = mockApi({ [`POST ${S}/c1/take`]: [409, { error: 'taken' }] });
    hands().update(source([mine('c1')]));
    await later();
    expect(posted(calls)).toEqual([`${S}/c1/take`]);
    expect(around.begun).toBe(0);
  });
  it('waiting when the page connects is taken then', async () => {
    const calls = mockApi({ [`POST ${S}/c1/take`]: { do: { look: {} }, agreed: false, warned: false }, [`POST ${S}/c1`]: {} });
    const h = hands();
    h.update([]);
    h.update(source([mine('c1')]));
    await later();
    expect(posted(calls)).toEqual([`${S}/c1/take`, `${S}/c1`]);
  });
  it('is done one at a time, in order', async () => {
    const take = (path: string) => ({ do: { open: { path } }, agreed: true, warned: false });
    const calls = mockApi({ [`POST ${S}/a/take`]: take('/worlds'), [`POST ${S}/b/take`]: take('/setups'), [`POST ${S}/a`]: {}, [`POST ${S}/b`]: {} });
    hands().update(source([mine('a'), mine('b')]));
    await later(10);
    expect(posted(calls)).toEqual([`${S}/a/take`]);
    await later(2 * SETTLE_MAX_MS);
    expect(posted(calls)).toEqual([`${S}/a/take`, `${S}/a`, `${S}/b/take`, `${S}/b`]);
    expect(opened).toEqual(['/worlds', '/setups']);
  });
});

describe('the result', () => {
  it('is sent again until shaked answers, and goes even when the page unloads', async () => {
    let tries = 0;
    const calls = mockApi({
      [`POST ${S}/c1/take`]: { do: { look: {} }, agreed: false, warned: false },
      [`POST ${S}/c1`]: () => { tries++; if (tries === 2) throw new TypeError('offline'); return tries < 3 ? [503, { error: 'busy' }] : {}; },
    });
    hands().update(source([mine('c1')]));
    await later(SETTLE_MAX_MS + 4 * RESULT_FIRST_WAIT);
    expect(posted(calls).filter((p) => p === `${S}/c1`)).toHaveLength(3);
    const sent = vi.mocked(fetch).mock.calls.filter(([url]) => String(url).endsWith('/c1'));
    expect(sent.every(([, init]) => init?.keepalive === true)).toBe(true);
  });
  it('stops being sent once shaked refuses it as too late', async () => {
    const calls = mockApi({ [`POST ${S}/c1/take`]: { do: { look: {} }, agreed: false, warned: false }, [`POST ${S}/c1`]: [409, { error: 'late' }] });
    hands().update(source([mine('c1')]));
    await later(4 * SETTLE_MAX_MS);
    expect(posted(calls).filter((p) => p === `${S}/c1`)).toHaveLength(1);
  });
  it('says the page was left when it unloads in the middle', async () => {
    const calls = mockApi({ [`POST ${S}/c1/take`]: { do: { point: { note: 'Press Deploy', wait: true } }, agreed: false, warned: false }, [`POST ${S}/c1`]: {} });
    const h = hands();
    h.update(source([mine('c1')]));
    await later(10);
    h.left();
    await later(10);
    expect(calls.at(-1)).toMatchObject({ path: `${S}/c1`, body: { page: ME, result: { error: LEFT } } });
  });
  it('stops an act for good when the page unloads, also back from the cache, and says how many steps were surely done', async () => {
    document.body.innerHTML = '<div role="tablist"><button role="tab">World</button></div>';
    let clicks = 0;
    document.querySelector('button')!.addEventListener('click', () => { clicks++; });
    const steps = [1, 2, 3].map(() => ({ do: 'click', control: look().controls[0] }));
    const calls = mockApi({ [`POST ${S}/c1/take`]: { do: { act: { steps, path: look().path } }, agreed: false, warned: false }, [`POST ${S}/c1`]: {} });
    const h = hands();
    h.update(source([mine('c1')]));
    await later(10);
    expect(clicks).toBe(1);
    h.left();
    window.dispatchEvent(new Event('pageshow'));
    await later(4 * SETTLE_MAX_MS);
    expect(clicks).toBe(1);
    const sent = calls.filter((c) => c.path === `${S}/c1`);
    expect(sent).toHaveLength(1);
    expect(sent[0].body).toMatchObject({ result: { error: LEFT, done: 1 } });
  });
  it('opens and takes nothing more once the page unloads, also back from the cache', async () => {
    const open = (path: string) => ({ do: { open: { path } }, agreed: false, warned: false });
    let answer: (take: unknown) => void = () => {};
    const calls = mockApi({ [`POST ${S}/a/take`]: () => new Promise((done) => { answer = done; }), [`POST ${S}/b/take`]: open('/setups') });
    const h = hands();
    h.update(source([mine('a'), mine('b')]));
    h.left();
    answer(open('/worlds'));
    await later(4 * SETTLE_MAX_MS);
    expect(opened).toEqual([]);
    expect(posted(calls)).toEqual([`${S}/a/take`]);
  });
  it.each<[string, unknown, object]>([
    ['an open', { open: { path: '/worlds' } }, { error: LEFT }],
    ['an act, of which surely nothing was done', { act: { steps: [], path: '/runs' } }, { error: LEFT, done: 0 }],
  ])('does not begin %s when the page unloads while it makes room', async (_what, todo, said) => {
    around.begin = () => true;
    const calls = mockApi({ [`POST ${S}/c1/take`]: { do: todo, agreed: false, warned: false }, [`POST ${S}/c1`]: {} });
    const h = hands();
    h.update(source([mine('c1')]));
    await later(10);
    h.left();
    await later(4 * SETTLE_MAX_MS);
    expect(opened).toEqual([]);
    expect(calls.filter((c) => c.path === `${S}/c1`).map((c) => c.body)).toEqual([{ page: ME, result: said }]);
  });
});

describe('another conversation, while a note waits for Next', () => {
  it('is told the tab is busy, not that it is closed, and the note stays', async () => {
    const T = '/api/assistant/sessions/s2/ui';
    const calls = mockApi({
      [`POST ${S}/c1/take`]: { do: { point: { note: 'Press Deploy', wait: true } }, agreed: false, warned: false }, [`POST ${S}/c1`]: {},
      [`POST ${T}/d1/take`]: { do: { look: {} }, agreed: false, warned: false }, [`POST ${T}/d1`]: {},
      [`POST ${T}/d2/take`]: { do: { act: { steps: [], path: '/runs' } }, agreed: false, warned: false }, [`POST ${T}/d2`]: {},
    });
    const h = hands();
    h.update([...source([mine('c1')]), { session: 's2', running: true, ui: [mine('d1')] }]);
    await later(10);
    expect(calls.find((c) => c.path === `${T}/d1`)?.body).toEqual({ page: ME, result: { error: BUSY } });
    // One that comes while the note already waits, too; of an act, surely nothing was done.
    h.update([...source([mine('c1')]), { session: 's2', running: true, ui: [mine('d2')] }]);
    await later(10);
    expect(calls.find((c) => c.path === `${T}/d2`)?.body).toEqual({ page: ME, result: { error: BUSY, done: 0, tried: false } });
    expect(getMarks().pointing?.note).toBe('Press Deploy');
    expect(posted(calls)).not.toContain(`${S}/c1`);
    answerNote(true);
    await later();
    expect(posted(calls)).toContain(`${S}/c1`);
  });
});

describe('a request planned on another page', () => {
  const tab = () => { document.body.innerHTML = '<div role="tablist"><button role="tab">World</button></div>'; return look().controls[0]; };
  async function result(todo: unknown) {
    const calls = mockApi({ [`POST ${S}/c1/take`]: { do: todo, agreed: true, warned: false }, [`POST ${S}/c1`]: {} });
    hands().update(source([mine('c1')]));
    await later(2 * SETTLE_MAX_MS);
    return (calls.find((c) => c.path === `${S}/c1`)?.body as { result: Record<string, unknown> }).result;
  }
  it('does nothing, and says which page it is on', async () => {
    const control = tab();
    let clicks = 0;
    document.querySelector('button')!.addEventListener('click', () => { clicks++; });
    const act = await result({ act: { steps: [{ do: 'click', control }], path: '/worlds?x=1' } });
    expect(act).toMatchObject({ done: 0, tried: false, error: expect.stringContaining('/runs'), look: { path: '/runs' } });
    expect(act.error).toContain('/worlds?x=1');
    const point = await result({ point: { control, note: 'Here', wait: false, path: '/worlds' } });
    expect(point.error).toContain('/runs');
    expect(getMarks().pointing).toBeNull();
    expect(clicks).toBe(0);
  });
  it('does nothing when it doesn’t say which page it was planned on', async () => {
    const control = tab();
    expect(await result({ act: { steps: [{ do: 'click', control }] } })).toMatchObject({ done: 0, tried: false, error: NO_PATH });
    expect(await result({ point: { control, note: 'Here', wait: false } })).toMatchObject({ error: NO_PATH });
  });
});

describe('a note that doesn’t wait', () => {
  it('stays after its answer ended, until something else is done on the page', async () => {
    const calls = mockApi({
      [`POST ${S}/c1/take`]: { do: { point: { note: 'It is here', wait: false } }, agreed: false, warned: false }, [`POST ${S}/c1`]: {},
      [`POST ${S}/c2/take`]: { do: { look: {} }, agreed: false, warned: false }, [`POST ${S}/c2`]: {},
    });
    const h = hands();
    h.update(source([mine('c1')]));
    await later();
    h.update([{ session: 's1', running: false, ui: [] }]);
    h.update([]);
    await later();
    expect(getMarks().pointing?.note).toBe('It is here');
    h.update(source([mine('c2')]));
    await later(2 * SETTLE_MAX_MS);
    expect(getMarks().pointing).toBeNull();
    expect(posted(calls)).toContain(`${S}/c2`);
  });
});

describe('withdrawn', () => {
  it('stops the work, takes the note away and sends nothing', async () => {
    const calls = mockApi({ [`POST ${S}/c1/take`]: { do: { point: { note: 'Press Deploy', wait: true } }, agreed: false, warned: false } });
    const h = hands();
    h.update(source([mine('c1')]));
    await later(10);
    expect(getMarks()).toMatchObject({ working: 's1', pointing: { note: 'Press Deploy', wait: true } });
    h.update(source([]));
    await later();
    expect(getMarks()).toMatchObject({ working: null, pointing: null });
    expect(posted(calls)).toEqual([`${S}/c1/take`]);
  });
  it('when its conversation ended and went from the list', async () => {
    mockApi({ [`POST ${S}/c1/take`]: { do: { point: { note: 'Here', wait: true } }, agreed: false, warned: false } });
    const h = hands();
    h.update(source([mine('c1')]));
    await later(10);
    h.update([]);
    await later(10);
    expect(getMarks()).toMatchObject({ working: null, pointing: null });
  });
  it('is not what a conversation being read again says: its list is not known yet', async () => {
    const calls = mockApi({ [`POST ${S}/c1/take`]: { do: { point: { note: 'Here', wait: true } }, agreed: false, warned: false }, [`POST ${S}/c1`]: {} });
    const h = hands();
    h.update(source([mine('c1')]));
    await later(10);
    h.update([{ session: 's1', running: true, ui: null }]);
    await later(10);
    expect(getMarks().pointing?.note).toBe('Here');
    answerNote(true);
    await later();
    expect(posted(calls)).toEqual([`${S}/c1/take`, `${S}/c1`]);
  });
  it('Stop ends the work and the answer', async () => {
    mockApi({ [`POST ${S}/c1/take`]: { do: { point: { note: 'Here', wait: true } }, agreed: false, warned: false } });
    const h = hands();
    h.update(source([mine('c1')]));
    await later(10);
    h.stop();
    await later(10);
    expect(around.stopped).toEqual(['s1']);
    expect(getMarks().working).toBeNull();
  });
  it('a step that was not done yet never runs', async () => {
    const steps = [{ do: 'click', control: { ref: 'e1', role: 'button', name: 'x', value: '', near: '', kind: 'asks' } }];
    const calls = mockApi({ [`POST ${S}/c1/take`]: { do: { act: { steps, path: '/runs' } }, agreed: true, warned: false }, [`POST ${S}/c1`]: {} });
    const h = hands();
    h.update(source([mine('c1')]));
    h.update(source([]));
    await later();
    expect(calls.some((c) => JSON.stringify(c.body).includes(STOPPED))).toBe(false);
    expect(posted(calls)).toEqual([`${S}/c1/take`]);
  });
});

describe('what it does', () => {
  async function result(take: unknown) {
    const calls = mockApi({ [`POST ${S}/c1/take`]: take, [`POST ${S}/c1`]: {} });
    hands().update(source([mine('c1')]));
    await later(2 * SETTLE_MAX_MS);
    return (calls.find((c) => c.path === `${S}/c1`)?.body as { result: unknown } | undefined)?.result;
  }
  it('points, waits for Next, then looks', async () => {
    const calls = mockApi({ [`POST ${S}/c1/take`]: { do: { point: { note: 'Press Deploy', wait: true } }, agreed: false, warned: false }, [`POST ${S}/c1`]: {} });
    hands().update(source([mine('c1')]));
    await later();
    expect(posted(calls)).toEqual([`${S}/c1/take`]);
    answerNote(true);
    await later();
    expect(calls.at(-1)?.body).toMatchObject({ result: { look: { title: 'Runs' } } });
  });
  it('a note closed without Next says so', async () => {
    const calls = mockApi({ [`POST ${S}/c1/take`]: { do: { point: { note: 'Here', wait: true } }, agreed: false, warned: false }, [`POST ${S}/c1`]: {} });
    hands().update(source([mine('c1')]));
    await later(10);
    answerNote(false);
    await later(10);
    expect(calls.at(-1)?.body).toMatchObject({ result: { error: NOT_PRESSED } });
  });
  it('opens a page of the app, but only the path when the screen isn’t shared', async () => {
    shared = false;
    expect(await result({ do: { open: { path: '/worlds?x=1' } }, agreed: false, warned: false }))
      .toEqual({ look: { path: '/worlds', title: '', lines: [], controls: [], dirty: false, cut: false } });
    expect(opened).toEqual(['/worlds?x=1']);
  });
  it('never leaves unsaved work unless the person agreed after a warning', async () => {
    reportOnScreen('draft', 'Unsaved changes: yes');
    expect(await result({ do: { open: { path: '/worlds' } }, agreed: true, warned: false })).toEqual({ error: WOULD_LOSE });
    expect(opened).toEqual([]);
    expect(await result({ do: { open: { path: '/worlds' } }, agreed: true, warned: true })).toMatchObject({ look: { path: '/worlds' } });
  });
  it('refuses to look, act or point when the screen isn’t shared', async () => {
    shared = false;
    const refused = (todo: unknown) => result({ do: todo, agreed: true, warned: false });
    expect(await refused({ look: {} })).toEqual({ error: NOT_SHARED });
    expect(await refused({ act: { steps: [], path: '/runs' } })).toEqual({ error: NOT_SHARED, done: 0, tried: false });
    expect(await refused({ point: { note: 'Here', wait: false } })).toEqual({ error: NOT_SHARED });
  });
  it.each(['//evil.example', '/api/runs', '/runs\\x', 'https://x.example/', '/a\u0007b', 'runs'])('never opens %j', async (path) => {
    expect(await result({ do: { open: { path } }, agreed: true, warned: true })).toEqual({ error: NOT_APP_PATH });
    expect(opened).toEqual([]);
  });
  it('on a page about keys, points at the page only', async () => {
    setPlace('/settings/models', '');
    const control = { ref: 'e1', role: 'button', name: 'Deploy', value: '', near: '', kind: 'asks' };
    expect(await result({ do: { point: { control, note: 'Here', wait: false, path: '/settings/models' } }, agreed: false, warned: false })).toEqual({ error: ONLY_THE_PAGE });
  });
  it('answers within shaked’s 30 seconds on a page that never settles, and says it may still be loading', async () => {
    document.body.innerHTML = '<div role="tablist"><button role="tab">World</button></div><p id="clock">0</p>';
    const busy = setInterval(() => { document.getElementById('clock')!.textContent = String(Date.now()); }, 100);
    const tab = look().controls[0];
    const steps = Array.from({ length: MAX_STEPS }, () => ({ do: 'click', control: tab }));
    const calls = mockApi({ [`POST ${S}/c1/take`]: { do: { act: { steps, path: look().path } }, agreed: false, warned: false }, [`POST ${S}/c1`]: {} });
    hands().update(source([mine('c1')]));
    await later(STEPS_SETTLE_MS + SETTLE_MAX_MS + 1000);
    clearInterval(busy);
    const sent = calls.find((c) => c.path === `${S}/c1`)?.body as { result: { done: number; look: { lines: string[] } } };
    expect(sent.result.done).toBe(MAX_STEPS);
    expect(sent.result.look.lines[0]).toBe(MAY_BE_LOADING);
    expect(STEPS_SETTLE_MS + 2 * SETTLE_MAX_MS).toBeLessThan(30_000);
  });
  it('says what it can’t do from a newer shaked', async () => {
    expect(await result({ do: { dance: {} }, agreed: false, warned: false })).toEqual({ error: UNKNOWN });
  });
});
