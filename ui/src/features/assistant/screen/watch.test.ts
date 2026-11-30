// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { get } from '@/api/client';
import { reportOnScreen } from '@/hooks/useOnScreen';
import { clickName } from './clickName';
import { FAILURES_FOR, ScreenWatch, TOASTS_FOR } from './ScreenWatch';

let watch: ScreenWatch;
let stop: () => void;

beforeEach(() => {
  watch = new ScreenWatch();
  watch.moved('/runs', '');
  stop = watch.start();
});
afterEach(() => { stop(); document.body.innerHTML = ''; vi.useRealTimers(); vi.unstubAllGlobals(); });

const $ = (css: string) => document.querySelector<HTMLElement>(css)!;
const read = () => watch.read(true);

function select(css: string) {
  document.getSelection()!.selectAllChildren($(css));
  watch.selected();
}

describe('the name of a click', () => {
  const nameOf = (html: string, css = '#t') => { document.body.innerHTML = html; return clickName($(css)); };
  it('is the nearest control’s label, then its words', () => {
    expect(nameOf('<button aria-label="Zoom in"><svg id="t"></svg></button>')).toBe('Zoom in');
    expect(nameOf('<div role="tab"><span id="t">Event</span> <b>log</b></div>')).toBe('Event log');
    expect(nameOf('<table><tbody><tr><td id="t">Refund</td><td>Failed</td></tr></tbody></table>')).toBe('Refund Failed');
    expect(nameOf(`<button id="t">${'long '.repeat(80)}</button>`)!.length).toBeLessThanOrEqual(80);
    expect(nameOf('<p id="t">Just words</p>')).toBeNull();
  });
  it('never reads a field, not even one in a row that was clicked', () => {
    expect(nameOf('<button><input id="t" value="secret"></button>')).toBeNull();
    expect(nameOf('<button><span contenteditable="true" id="t">typed</span></button>')).toBeNull();
    const row = '<table><tbody><tr><td id="t">Name</td><td><textarea>typed words</textarea><select><option>chosen</option></select><i contenteditable>typed too</i></td></tr></tbody></table>';
    expect(nameOf(row)).toBe('Name');
  });
  it('is nothing in a form with a password field, or on the assistant', () => {
    expect(nameOf('<form><input type="password"><button id="t">Save my key</button></form>')).toBeNull();
    expect(nameOf('<form><input type="text"><button id="t">Save</button></form>')).toBe('Save');
    expect(nameOf('<aside data-assistant><button id="t">Send</button></aside>')).toBeNull();
  });
});

describe('what the person did', () => {
  it('lists pages and clicks in order, even when the page stops the click', () => {
    document.body.innerHTML = '<button id="a">Timeline</button><aside data-assistant><button id="b">Send</button></aside>';
    $('#a').addEventListener('click', (e) => e.stopPropagation());
    $('#a').click();
    $('#b').click();
    watch.moved('/runs/r/b', '?step=2');
    watch.moved('/runs/r/b', '?step=3');
    expect(read().recent).toEqual(['opened /runs', 'clicked "Timeline"', 'opened /runs/r/b?step=2']);
    expect(read().path).toBe('/runs/r/b?step=3');
  });
  it('keeps nothing of a private page written another way', () => {
    watch.moved('/%73ettings/models/', '?key=x');
    document.body.innerHTML = '<h1>Models</h1><button>Add sk-live</button>';
    $('button').click();
    expect(read()).toEqual({ path: '/%73ettings/models/', title: 'Models', details: [], selection: '', problems: [], recent: [] });
    watch.moved('/runs', '');
    expect(read().recent).toEqual(['opened /runs', 'opened /%73ettings/models/', 'opened /runs']);
  });
  it('keeps nothing of a private page, also once the person has left it', async () => {
    watch.moved('/settings/models', '?x=1');
    document.body.innerHTML = '<h1>Models</h1><button>Add sk-live</button><p id="p">sk-live</p><div role="alert">key refused</div>';
    $('button').click();
    select('#p');
    watch.toasted({ id: 1, type: 'error', title: 'key refused' });
    vi.stubGlobal('fetch', vi.fn(async () => new Response('{"error":"no"}', { status: 400 })));
    await get('/api/runs').catch(() => {});
    expect(read()).toEqual({ path: '/settings/models', title: 'Models', details: [], selection: '', problems: [], recent: [] });
    document.body.innerHTML = '';
    watch.moved('/runs', '');
    expect(read()).toMatchObject({ selection: '', problems: [], recent: ['opened /runs', 'opened /settings/models', 'opened /runs'] });
  });
});

describe('turned off', () => {
  it('keeps nothing while it is off, and forgets what was there', async () => {
    document.body.innerHTML = '<button>Private row</button><p id="p">secret</p>';
    const doThings = async () => {
      $('button').click();
      select('#p');
      watch.toasted({ id: Math.random(), type: 'error', title: 'failed' });
      vi.stubGlobal('fetch', vi.fn(async () => new Response('{"error":"no"}', { status: 400 })));
      await get('/api/runs').catch(() => {});
      watch.moved(`/runs/${Math.random()}`, '');
    };
    await doThings();
    watch.share(false);
    await doThings();
    watch.moved('/worlds', '');
    watch.share(true);
    expect(read()).toMatchObject({ path: '/worlds', selection: '', problems: [], recent: [] });
  });
});

describe('what the page shows', () => {
  it('reads the shown title, what components report and the errors in place', () => {
    document.body.innerHTML = '<aside data-assistant><h1>Not this</h1><p role="alert">nor this</p></aside><h1>Refund <b>task</b></h1>'
      + '<p role="alert">Couldn’t save</p><form><input type="password"><p role="alert">bad key</p></form>';
    reportOnScreen('a', 'Tab: Timeline');
    reportOnScreen('b', 'Filter: Failed');
    reportOnScreen('a', 'Tab: Event log');
    expect(read()).toMatchObject({ title: 'Refund task', details: ['Filter: Failed', 'Tab: Event log'], problems: ['Couldn’t save'] });
    reportOnScreen('a', null);
    reportOnScreen('b', null);
    expect(read().details).toEqual([]);
  });
  it('keeps failed requests for two minutes, without their query, and never those for keys or its own', async () => {
    vi.useFakeTimers();
    vi.stubGlobal('fetch', vi.fn(async () => new Response('{"error":"shaked is busy"}', { status: 503 })));
    for (const path of ['/api/runs?q=typed', '/api/runs?q=typed', '/api/models/keys', '/api/assistant/sessions']) await get(path).catch(() => {});
    expect(read().problems).toEqual(['GET /api/runs: shaked is busy']);
    vi.advanceTimersByTime(FAILURES_FOR + 1);
    expect(read().problems).toEqual([]);
  });
  it('keeps error and warning toasts for a minute, each once', () => {
    vi.useFakeTimers();
    const failed = { id: 1, type: 'error', title: 'Export failed', description: 'timeout' };
    watch.toasted(failed);
    watch.toasted({ id: 2, title: 'Deleted' });
    expect(read().problems).toEqual(['Export failed: timeout']);
    vi.advanceTimersByTime(TOASTS_FOR + 1);
    watch.toasted(failed);
    expect(read().problems).toEqual([]);
  });
});

describe('the selected text', () => {
  beforeEach(() => {
    document.body.innerHTML = '<p id="p">a stale answer</p><p id="q">another</p><button id="out">x</button>'
      + '<aside data-assistant><p id="own">my words</p><textarea id="composer"></textarea></aside><form id="f"><input type="password"><p>secret</p></form>';
    select('#p');
  });
  const clear = () => { document.getSelection()!.removeAllRanges(); watch.selected(); };

  it('stays when the person turns to the composer, and then until they choose another', () => {
    expect(watch.getSelection()).toBe('a stale answer');
    $('#composer').focus();
    clear();
    expect(watch.getSelection()).toBe('a stale answer');
    $('#composer').blur();
    clear();
    expect(watch.getSelection()).toBe('a stale answer');
    select('#q');
    expect(watch.getSelection()).toBe('another');
  });
  it('stays when they press anywhere on the panel', () => {
    $('#own').dispatchEvent(new Event('pointerdown', { bubbles: true }));
    clear();
    expect(watch.getSelection()).toBe('a stale answer');
  });
  it('goes when they clear it on the page, open another page or take it out', () => {
    $('#out').dispatchEvent(new Event('pointerdown', { bubbles: true }));
    clear();
    expect(watch.getSelection()).toBe('');
    select('#p');
    watch.moved('/runs', '?step=3');
    expect(watch.getSelection()).toBe('a stale answer');
    watch.moved('/experiments', '');
    expect(watch.getSelection()).toBe('');
  });
  it('is never the assistant’s own text, a form with a password, or what a field holds', () => {
    clear();
    for (const css of ['#own', '#f', 'body']) {
      watch.clearSelection();
      select(css);
      expect(watch.getSelection()).toBe('');
    }
  });
});
