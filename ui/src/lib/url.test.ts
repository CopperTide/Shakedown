import { describe, expect, it } from 'vitest';
import { inApp, isUnder, path, qs, routedPath } from './url';

describe('paths', () => {
  it('encodes each interpolated segment and nothing else', () => {
    expect(path`/api/branches/${'a/b c'}/rows`).toBe('/api/branches/a%2Fb%20c/rows');
    expect(path`/api/runs`).toBe('/api/runs');
    expect(path`/api/x/${3}`).toBe('/api/x/3');
  });
  it('builds a query in the order given, values encoded', () => {
    expect(qs({ seq: 4, keys: 'a/1,b 2' })).toBe('?seq=4&keys=a%2F1%2Cb%202');
    expect(qs({ a: 'x', b: 'y&z' })).toBe('?a=x&b=y%26z');
  });
});

describe('the path the router matches', () => {
  it.each([
    ['/%73ettings/models', '/settings/models'],
    ['/Settings/Models/', '/settings/models'],
    ['/settings%2Fmodels', '/settings/models'],
    ['/runs?x=%2F#top', '/runs'],
    ['/x%zz%73', '/x%zzs'],
    ['/a%E2%82', '/a�'],
    ['/%C3%A9t%C3%A9', '/été'],
    ['/', '/'],
    ['//', '/'],
  ])('%s is %s', (raw, routed) => expect(routedPath(raw)).toBe(routed));
  it('knows a page and those below it, however the path is written', () => {
    expect(isUnder('/%73ettings/models/x', ['/settings'])).toBe(true);
    expect(isUnder('/settingsx', ['/settings'])).toBe(false);
    expect(isUnder('/runs/settings', ['/settings'])).toBe(false);
  });
});

describe('inApp', () => {
  it('takes only paths inside the app', () => {
    for (const ok of ['/', '/runs/r/b?step=17', '/%5Cx']) expect(inApp(ok)).toBe(ok);
    for (const other of ['//evil.example', '/\\evil.example', '/\t/evil.example', 'runs', 'https://a.example', 'javascript:x', '', null, 4]) expect(inApp(other)).toBeNull();
  });
});
