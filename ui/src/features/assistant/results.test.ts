import { describe, expect, it } from 'vitest';
import { asDiagnosis, asDocSections, asFixResult, mean, testQuestion } from './results';
import { NO_USAGE, USAGE } from './testing';
import { cachedPercent, endLine, usageRows } from './usageText';
import type { EndItem } from '@/model/assistant';

describe('cards are drawn only from results of their shape', () => {
  it('anything else is null', () => {
    for (const odd of [null, undefined, 'cut off {"headline"', 4, [], {}, { headline: 'x' }, { with_fix: {}, without_fix: {} }]) {
      expect(asDiagnosis(odd)).toBeNull();
      expect(asFixResult(odd)).toBeNull();
      expect(asDocSections(odd)).toBeNull();
    }
  });
  it('a diagnosis keeps what it can read, and links only into the app', () => {
    const d = asDiagnosis({ headline: 'H', cause: 'C', step: 17, page: '//evil.example', evidence: [{ step: 3, quote: 'q', page: '/runs/r/b?step=3' }, { step: 4 }, null], fixes: 'none' });
    expect(d).toMatchObject({ step: 17, page: null, agent: '', evidence: [{ step: 3, quote: 'q', shows: '', page: '/runs/r/b?step=3', common: false, shortened: false }], fixes: [] });
  });
  it('a diagnosis’s quote says when it recurs or was shortened, only when shaked says so', () => {
    const d = asDiagnosis({ headline: 'H', cause: 'C', evidence: [{ step: 3, quote: 'timed out', common: true }, { step: 4, quote: 'q', shortened: true }, { step: 5, quote: 'q', common: 'true' }] });
    expect(d?.evidence.map((e) => [e.common, e.shortened])).toEqual([[true, false], [false, true], [false, false]]);
  });
  it('a tested fix reads each side', () => {
    const arm = (passed: number) => ({ passed, scored: 2, reruns: [{ branch: 'x', status: 'passed', page: '/runs/r/x', seconds: 4 }, {}] });
    const r = asFixResult({ with_fix: arm(2), without_fix: arm(0), from: { starts_at_step: 15 } });
    expect(r?.withFix).toEqual({ passed: 2, scored: 2, notScored: 0, reruns: [
      { branch: 'x', page: '/runs/r/x', status: 'passed', seconds: 4, cost: null }, { branch: '', page: null, status: 'unknown', seconds: null, cost: null },
    ] });
    expect(r).toMatchObject({ from: { step: 15 }, original: null });
  });
  it('a section says its file and lines', () => {
    expect(asDocSections({ sections: [{ file: 'a.md', heading: 'H', lines: [4, 9], text: 't' }] })).toEqual([{ where: 'a.md:4-9', heading: 'H', text: 't' }]);
  });
  it('the question that tests a fix has one full stop after its title; a mean leaves out what is unknown', () => {
    expect(testQuestion({ title: 'Check twice.', kind: 'prompt', detail: 'Add a rule.' })).toBe('Test this fix: Check twice. Add a rule.');
    expect([mean([1, null, 3]), mean([null]), mean([])]).toEqual([2, null, null]);
  });
});

describe('what an answer used', () => {
  const end = (more: Partial<EndItem> = {}): EndItem => ({ id: 1, kind: 'end', end: 'done', usage: USAGE, helpers: NO_USAGE, seconds: 12, ...more });
  it('is one line: time, cost and the cached share', () => {
    expect(cachedPercent(USAGE)).toBe(83);
    expect(endLine(end())).toBe('12 s · $0.04 · 83% cached');
    expect(endLine(end({ end: 'stopped', usage: NO_USAGE, seconds: 0.4 }))).toBe('Stopped · under 1 s');
    expect(endLine(end({ end: 'limit', usage: { ...USAGE, cache_read_tokens: 0, unpriced_calls: 1 } }))).toBe('Reached its limit · 12 s · at least $0.04');
    expect(endLine(end({ usage: { ...USAGE, cost_usd: 0, unpriced_calls: 3 } }))).toBe('12 s · cost unknown · 83% cached');
  });
  it('the details give both prices, and helpers only when there were some', () => {
    const rows = Object.fromEntries(usageRows(end({ helpers: { ...USAGE, calls: 1, cost_usd: 0.01 } })));
    expect(rows).toMatchObject({ 'List price': '$0.04', 'List price without the cache': '$0.20', 'Part of it for helpers': '$0.01 · 1 call', 'First words after': '0.8 s' });
    expect(usageRows(end()).some(([label]) => label.includes('helpers'))).toBe(false);
  });
});
