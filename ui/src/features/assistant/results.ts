// The results that get a card of their own. A failed call's result is a string and so is a very
// large one, so each is checked field by field; null means it is shown like any other result.
import { asRecord } from '@/lib/record';
import { inApp } from '@/lib/url';

type Obj = Record<string, unknown>;
const str = (v: unknown) => (typeof v === 'string' ? v : '');
const num = (v: unknown) => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const rows = (v: unknown): Obj[] => (Array.isArray(v) ? v.map(asRecord) : []);

/** `common`: the quote is in many other steps, and holds since the diagnosis is about it. `shortened`: it was cut. Each only when shaked says so. */
export interface Evidence { step: number | null; quote: string; shows: string; page: string | null; common: boolean; shortened: boolean }
export interface Fix { title: string; kind: string; detail: string }
export interface Diagnosis {
  headline: string; cause: string; step: number | null; source: string; agent: string; confidence: string;
  evidence: Evidence[]; fixes: Fix[]; page: string | null;
}

export function asDiagnosis(v: unknown): Diagnosis | null {
  const d = asRecord(v);
  if (!str(d.headline) || !str(d.cause)) return null;
  return {
    headline: str(d.headline), cause: str(d.cause), step: num(d.step), source: str(d.source), agent: str(d.agent), confidence: str(d.confidence),
    evidence: rows(d.evidence).filter((e) => str(e.quote)).map((e) => ({
      step: num(e.step), quote: str(e.quote), shows: str(e.shows), page: inApp(e.page), common: e.common === true, shortened: e.shortened === true,
    })),
    fixes: rows(d.fixes).filter((f) => str(f.title)).map((f) => ({ title: str(f.title), kind: str(f.kind), detail: str(f.detail) })),
    page: inApp(d.page),
  };
}

/** The question that has a fix tested. */
export const testQuestion = (f: Fix) => `Test this fix: ${f.title.replace(/[.\s]+$/, '')}. ${f.detail}`.trim();

export interface Rerun { branch: string; page: string | null; status: string; seconds: number | null; cost: number | null }
export interface Arm { passed: number; scored: number; notScored: number; reruns: Rerun[] }
export interface FixResult {
  fix: unknown; why: string; note: string; original: { status: string; page: string | null } | null;
  from: { step: number | null; why: string }; withFix: Arm; withoutFix: Arm;
}

function asArm(v: unknown): Arm | null {
  const a = asRecord(v);
  const [passed, scored] = [num(a.passed), num(a.scored)];
  if (passed === null || scored === null || !Array.isArray(a.reruns)) return null;
  const reruns = rows(a.reruns).map((r) => ({
    branch: str(r.branch), page: inApp(r.page), status: str(r.status) || 'unknown', seconds: num(r.seconds), cost: num(r.cost_usd),
  }));
  return { passed, scored, notScored: num(a.not_scored) ?? 0, reruns };
}

export function asFixResult(v: unknown): FixResult | null {
  const r = asRecord(v);
  const [withFix, withoutFix] = [asArm(r.with_fix), asArm(r.without_fix)];
  if (!withFix || !withoutFix) return null;
  const [original, from] = [asRecord(r.original), asRecord(r.from)];
  return {
    fix: r.fix, why: str(r.why), note: str(r.note), withFix, withoutFix,
    original: original.page || original.status ? { status: str(original.status), page: inApp(original.page) } : null,
    from: { step: num(from.starts_at_step), why: str(from.why) },
  };
}

/** The mean of the values that are known; null when none is. */
export function mean(values: (number | null)[]): number | null {
  const known = values.filter((v) => v !== null);
  return known.length ? known.reduce((a, b) => a + b, 0) / known.length : null;
}

export interface DocSection { where: string; heading: string; text: string }

/** What a search of the docs found; null when the result isn't one. */
export function asDocSections(v: unknown): DocSection[] | null {
  const { sections } = asRecord(v);
  if (!Array.isArray(sections)) return null;
  return rows(sections).map((s) => {
    const [a, b] = Array.isArray(s.lines) ? s.lines : [];
    return { where: `${str(s.file)}${a != null ? `:${String(a)}${b != null ? `-${String(b)}` : ''}` : ''}`, heading: str(s.heading), text: str(s.text) };
  });
}
