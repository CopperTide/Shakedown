// @vitest-environment jsdom
// Which paths the assistant may open and act on, judged on the path the router matches: written
// in another case, encoded, with a trailing slash, or with %2F, a page is still that page.
import { describe, expect, it } from 'vitest';
import { appPath, isLocked, linkPath } from './where';

const link = (href: string) => Object.assign(document.createElement('a'), { href });

describe('paths the assistant may open', () => {
  it.each(['/', '/runs', '/runs/r1/b1?step=3', '/experiments/x#top', '/apis', '/settings/models'])('opens %s', (path) => {
    expect(appPath(path)).toBe(path);
  });
  it.each([
    '/runs?scenario=27&setup=Solo&model=gpt-5&from=2026-11-01&to=2026-11-08',
    '/runs/R/B?step=17&fork=1&action=Message&agent=ops&outcome=error,refused&q=refund%20id',
    '/compare?branches=b1,b2,b3', '/experiments/compare?ids=e1,e2',
  ])('opens %s with the view its address keeps', (path) => {
    expect(appPath(path)).toBe(path);
  });
  it.each(['/api', '/API/x', '/%61pi/x', '/api/', '/runs/../api/x', '/runs/./x', '/runs/%2e%2e/api', '/runs%2f..%2fapi', '/x/%2E',
    '/api/runs?scenario=27', 'https://evil.example/runs?step=1', '//evil.example/runs?step=1', '/runs?q=https://evil.example'])('never opens %s', (path) => {
    expect(appPath(path)).toBeNull();
  });
  it('follows links the same way', () => {
    expect(linkPath(link('/%61pi/runs'))).toBeNull();
    expect(linkPath(link('/runs%2F..%2Fapi'))).toBeNull();
    expect(linkPath(link('/runs?status=failed'))).toBe('/runs?status=failed');
  });
});

describe('pages nothing is done on', () => {
  it.each(['/settings', '/settings/', '/Settings/keys', '/%73ettings', '/settings%2Fproject', '/%53ETTINGS/models', '/get-started', '/connect/claude'])('%s is locked', (path) => {
    expect(isLocked(path)).toBe(true);
  });
  it.each(['/', '/runs', '/settingsx', '/connected', '/runs/settings'])('%s is not', (path) => {
    expect(isLocked(path)).toBe(false);
  });
});
