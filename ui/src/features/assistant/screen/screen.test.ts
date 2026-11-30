import { describe, expect, it } from 'vitest';
import { type Around, NOTHING, buildScreen } from './buildScreen';
import { pageLabel, suggestionsFor } from './pages';
import { isPrivateCall, isPrivatePage, redact } from './privacy';

const around = (more: Partial<Around> = {}): Around => ({
  pathname: '/runs/r/b', search: '?step=17', title: ' Task\n 27 ', details: ['Tab: Event log'], selection: ' some text ', problems: ['GET /api/x: down'], recent: ['opened /runs'], ...more,
});
const many = (n: number) => Array.from({ length: n }, (_, i) => `entry ${i}`);

describe('what is sent about the page', () => {
  it('is the page, one line an entry', () => {
    expect(buildScreen(around(), true)).toEqual({
      path: '/runs/r/b?step=17', title: 'Task 27', details: ['Tab: Event log'], selection: 'some text', problems: ['GET /api/x: down'], recent: ['opened /runs'],
    });
  });
  it('is bounded, and keeps the newest', () => {
    const s = buildScreen(around({ details: many(40), problems: ['x'.repeat(900)], recent: many(40), selection: 'y'.repeat(9000) }), true);
    expect(s.details).toHaveLength(12);
    expect(s.details.at(-1)).toBe('entry 39');
    expect(s.recent).toEqual(many(40).slice(-10));
    expect(s.problems[0]).toHaveLength(300);
    expect(s.selection).toHaveLength(1500);
  });
  it('names a problem once; something done twice stays', () => {
    const s = buildScreen(around({ problems: ['a', 'b', 'a', ' '], recent: ['x', 'y', 'x'] }), true);
    expect(s.problems).toEqual(['b', 'a']);
    expect(s.recent).toEqual(['x', 'y', 'x']);
  });
  it('is nothing when turned off', () => expect(buildScreen(around(), false)).toEqual(NOTHING));
  it.each(['/settings/models', '/settings/tokens', '/get-started', '/connect', '/connect/', '/Settings/Models', '/settings/observability',
    '/%73ettings/models', '/settings%2Fmodels', '/settings/models/', '/settings/assistant'])('is only the path and title on %s', (pathname) => {
    expect(buildScreen(around({ pathname, search: '?token=abc' }), true)).toEqual({ ...NOTHING, path: pathname, title: 'Task 27' });
  });
});

describe('privacy', () => {
  it('knows the private pages and calls by whole path parts', () => {
    expect(isPrivatePage('/settings/project')).toBe(false);
    expect(isPrivatePage('/connections')).toBe(false);
    expect(isPrivateCall('/api/models/keys/k1/test')).toBe(true);
    expect(isPrivateCall('/api/modelsandmore')).toBe(false);
  });
  it('takes out sign-ins in addresses, keys and tokens', () => {
    expect(redact('clone https://me:secret@git.example/x failed')).toBe('clone https://…@git.example/x failed');
    expect(redact('bad key sk-ant-abc123456789 here')).toBe('bad key … here');
    expect(redact('Authorization: Bearer abc.def')).toBe('Authorization: Bearer …');
    expect(redact('task-27 at sk-8 by a@b.example')).toBe('task-27 at sk-8 by a@b.example');
  });
});

describe('pages', () => {
  it.each([
    ['/runs/r/b?step=17', 'Run · step 17'], ['/runs/r/b', 'Run'], ['/run?run=r&branch=b&step=2', 'Run · step 2'], ['/run', 'Run once'], ['/runs', 'Runs'],
    ['/experiments/e1', 'Experiment results'], ['/experiments/new', 'New experiment'], ['/experiments/file/x', 'Experiment'], ['/setups/solo', 'Agent setup'],
    ['/settings/models', 'Settings'], ['/compare?branches=a,b', 'Comparison of runs'], ['/nowhere', 'This page'],
  ])('%s is %s', (path, label) => expect(pageLabel(path)).toBe(label));
  it('suggests what fits', () => {
    expect(suggestionsFor('/runs/r/b', ['Status: Failed'])).toContain('Why did this fail?');
    expect(suggestionsFor('/runs/r/b', ['Status: Passed'])).not.toContain('Why did this fail?');
    expect(suggestionsFor('/experiments/e1', [])).toContain('Which setup is best, and is the difference real?');
    expect(suggestionsFor('/worlds/mill', [])).toContain('Check this for mistakes');
    expect(suggestionsFor('', [])).toContain('Show me my latest failed runs');
  });
  it('offers a tour only when the page goes along, so the assistant can point at it', () => {
    for (const path of ['/', '/runs', '/worlds']) expect(suggestionsFor(path, [])).toContain('Show me around');
    expect(suggestionsFor('', [])).not.toContain('Show me around');
    expect(suggestionsFor('/runs/r/b', [])).not.toContain('Show me around');
    for (const path of ['', '/', '/runs/r/b', '/worlds/mill', '/compare']) expect(suggestionsFor(path, ['Status: Failed']).length).toBeLessThanOrEqual(3);
  });
  it('Settings › Assistant is private, and so are its calls', () => {
    expect(isPrivatePage('/settings/assistant')).toBe(true);
    expect(isPrivateCall('/api/assistant/memory')).toBe(true);
    expect(isPrivateCall('/api/assistant/kit')).toBe(true);
    expect(isPrivateCall('/api/assistant/sessions')).toBe(false);
  });
});
