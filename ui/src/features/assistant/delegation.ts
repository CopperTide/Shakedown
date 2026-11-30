// A `delegate` call as the page draws it: one entry per subagent, from its row while it works and
// from its result once it ended. Each field is read on its own, so a call from an older shaked, a
// state this page doesn't know, or a result cut to text still draws.
import { plural } from '@/lib/plural';
import { asRecord } from '@/lib/record';
import { inApp, isUnder, qs } from '@/lib/url';
import type { ToolItem } from '@/model/assistant';
import { humanized } from './operations';
import { toolTitle } from './toolTitles';

type Obj = Record<string, unknown>;
const str = (v: unknown) => (typeof v === 'string' ? v : '');
const num = (v: unknown) => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const count = (v: unknown) => { const n = num(v); return n !== null && n >= 0 ? Math.floor(n) : null; };
const list = (v: unknown): Obj[] => (Array.isArray(v) ? v.map(asRecord) : []);
const strings = (v: unknown): string[] => (Array.isArray(v) ? v.filter((s): s is string => typeof s === 'string' && !!s.trim()) : []);
/** The first letter in upper case: shaked's reasons are written to go after a colon. */
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

export const DELEGATE = 'delegate';

/** Where a quote is from: a run's step, lines of Shakedown's docs, or an experiment's results. */
export type Source =
  | { kind: 'step'; branch: string; step: number | null }
  | { kind: 'docs'; file: string; from: number | null; to: number | null }
  | { kind: 'results'; experiment: string };
/**
 * A quote, where it is from, and what shaked found. `page`, once the quote holds: for a step or an
 * experiment its page in the app, for the docs the address of the checked lines; null when it
 * doesn't hold, or when an older shaked didn't say. `problem`: why it doesn't hold. `common`: it
 * holds though it is in many other steps or rows, since the claim is about it. `shortened`: it was
 * cut to fit the report's share. Each only when shaked says so.
 */
export interface Quote { source: Source; quote: string; page: string | null; problem: string; common: boolean; shortened: boolean }
/**
 * `verified` only when shaked says so; `problem`: why a claim isn't, such as no evidence or only
 * ids. `shortened`: it or one of its quotes was cut after it was checked.
 */
export interface Claim { claim: string; verified: boolean; problem: string; shortened: boolean; quotes: Quote[] }
/** `…LeftOut`: how many shaked left out to fit the report in its share. */
export interface Report { answer: string; claims: Claim[]; openQuestions: string[]; claimsLeftOut: number; openQuestionsLeftOut: number }
/** How many claims the report has, and how many of them hold. */
export interface Checked { claims: number; verified: number }

/** One subagent. `state` is shaked's word, also one this page doesn't know. */
export interface Subagent {
  agent: string; task: string; state: string; steps: number | null; cost: number | null; doing: string;
  report: Report | null; checked: Checked | null; limit: string; error: string; found: string;
}

/** `cut`: the result came as text, too long to send whole, so only the rows are known. */
export interface Delegation { subagents: Subagent[]; cut: boolean }

/** States after which a subagent does nothing more. */
const OPEN = new Set(['waiting', 'working']);
export const isOpen = (state: string) => OPEN.has(state);

/** A page of the app; never one of shaked's own addresses, which give JSON. */
function appPage(v: unknown): string | null {
  const page = inApp(v);
  return page && !isUnder(page, ['/api']) ? page : null;
}

/** The address of a docs quote's lines, made from its own fields, once shaked found them there. */
function docsPage(source: Source & { kind: 'docs' }, found: boolean): string | null {
  const { file, from, to } = source;
  return found && file && from !== null && to !== null && to >= from ? `/api/docs/read${qs({ file, from, lines: to - from + 1 })}` : null;
}

function quoteOf(source: Source, q: Obj): Quote {
  const page = source.kind === 'docs' ? docsPage(source, typeof q.page === 'string') : appPage(q.page);
  return { source, quote: str(q.quote), page, problem: str(q.problem), common: q.common === true, shortened: q.shortened === true };
}

/** Its quotes in the order shaked checks them: steps, then the docs, then results. */
function quotesOf(c: Obj): Quote[] {
  return [
    ...list(c.evidence).map((q) => quoteOf({ kind: 'step', branch: str(q.branch), step: num(q.step) }, q)),
    ...list(c.docs).map((q) => quoteOf({ kind: 'docs', file: str(q.file), from: count(q.from), to: count(q.to) }, q)),
    ...list(c.results).map((q) => quoteOf({ kind: 'results', experiment: str(q.experiment) }, q)),
  ];
}

function claimOf(c: Obj): Claim {
  return { claim: str(c.claim), verified: c.verified === true, problem: str(c.problem), shortened: c.shortened === true, quotes: quotesOf(c) };
}

function reportOf(v: unknown): Report | null {
  if (!v || typeof v !== 'object') return null;
  const r = asRecord(v);
  return {
    answer: str(r.answer), claims: list(r.claims).map(claimOf).filter((c) => c.claim), openQuestions: strings(r.open_questions),
    claimsLeftOut: count(r.claims_left_out) ?? 0, openQuestionsLeftOut: count(r.open_questions_left_out) ?? 0,
  };
}

/** shaked's count; a result from before it has none, so its report's own claims are counted. */
function checkedOf(v: unknown, report: Report | null): Checked | null {
  const [claims, verified] = [count(asRecord(v).claims), count(asRecord(v).verified)];
  if (claims !== null && verified !== null && verified <= claims) return { claims, verified };
  return report && { claims: report.claims.length, verified: report.claims.filter((c) => c.verified).length };
}

/** A row's task is only its start: the whole task is in the call's input, so that comes first. */
const CUT = '… (cut)';
function taskOf(...tasks: unknown[]): string {
  const task = tasks.map(str).find(Boolean) ?? '';
  return task.endsWith(CUT) ? `${task.slice(0, -CUT.length)}…` : task;
}

/** A row that is still open on a call that ended was cut short: shaked stops them all at the end. */
function stateOf(row: Obj, result: Obj, callOpen: boolean): string {
  const state = str(row.state) || str(result.state) || (callOpen ? 'waiting' : 'unknown');
  return isOpen(state) && !callOpen ? 'stopped' : state;
}

/** The subagents of a `delegate` call, in the order of its tasks. */
export function delegationOf(t: ToolItem): Delegation {
  const [rows, tasks] = [list(t.subagents), list(asRecord(t.input).tasks)];
  const results = list(asRecord(t.result).results);
  const callOpen = t.state === 'waiting' || t.state === 'running';
  const length = Math.max(rows.length, results.length, tasks.length);
  const subagents = Array.from({ length }, (_, at): Subagent => {
    const [row, result, task] = [rows[at] ?? {}, results[at] ?? {}, tasks[at] ?? {}];
    const report = reportOf(result.report);
    return {
      agent: str(row.agent) || str(result.agent) || str(task.agent) || 'subagent', task: taskOf(task.task, result.task, row.task),
      state: stateOf(row, result, callOpen),
      steps: num(row.steps) ?? num(result.steps), cost: num(row.cost_usd) ?? num(asRecord(result.usage).cost_usd),
      doing: callOpen ? str(row.doing) : '', report, checked: checkedOf(result.checked, report),
      limit: str(result.limit), error: str(result.error), found: str(result.found),
    };
  });
  return { subagents, cut: typeof t.result === 'string' && rows.length > 0 };
}

/**
 * Whether the call draws as subagents: once shaked sent their rows or results, or while it runs.
 * A call refused before any started (an unknown subagent) is a call like any other.
 */
export function hasSubagents(t: ToolItem): boolean {
  const open = (t.state === 'waiting' && !t.approval) || t.state === 'running';
  return list(t.subagents).length > 0 || list(asRecord(t.result).results).length > 0 || (open && list(asRecord(t.input).tasks).length > 0);
}

const MAX_TASK = 72;
/** A task in one short line. */
export function shortTask(task: string): string {
  const line = task.replace(/\s+/g, ' ').trim();
  return line.length > MAX_TASK ? `${line.slice(0, MAX_TASK).trimEnd()}…` : line;
}

/**
 * What a subagent does now, in words: shaked sends a call as its tool's name and the start of
 * its input as JSON ("runs_steps {…}"), or with what that call says it does ("read_run: …").
 */
export function doingText(doing: string): string {
  const call = /^([a-z][a-z0-9_]*)(?:: (.+)| (\{.*))?$/s.exec(doing.trim());
  if (!call || (!call[2] && !call[3])) return cap(doing.trim());
  let input: unknown = {};
  try { input = call[3] ? JSON.parse(call[3]) : {}; } catch { /* cut short: the title without it */ }
  const title = toolTitle({ id: 0, kind: 'tool', name: call[1], input, state: 'running' });
  return call[2] ? `${title}: ${call[2]}` : title;
}

const LIMITS: Record<string, string> = {
  calls: 'Used all its model calls', cost: 'Reached its cost limit', time: 'Ran out of time',
  question: 'The question reached its own limit', error: 'A model call failed',
};
export const limitText = (limit: string) => (Object.hasOwn(LIMITS, limit) ? LIMITS[limit] : `Reached a limit (${limit})`);

/** "2 of 3 claims checked", for its row. */
export const checkedShort = (c: Checked) => (c.claims ? `${c.verified} of ${plural(c.claims, 'claim')} checked` : 'no checked claims');

/** What shaked checked, in a sentence: "2 of 3 claims checked: their quotes are in the record." */
export function checkedText(c: Checked): string {
  if (!c.claims) return 'The answer has no checked claims.';
  if (!c.verified) return `${checkedShort(c)}: none has its quotes in the record.`;
  return `${checkedShort(c)}: ${c.verified === 1 ? 'its quotes are' : 'their quotes are'} in the record.`;
}

/** What shaked left out to fit the report in its share; '' when nothing. */
export function leftOutText(r: Report): string {
  const parts = [r.claimsLeftOut > 0 && plural(r.claimsLeftOut, 'more claim'), r.openQuestionsLeftOut > 0 && plural(r.openQuestionsLeftOut, 'more open question')]
    .filter((p): p is string => !!p);
  if (!parts.length) return '';
  const one = r.claimsLeftOut + r.openQuestionsLeftOut === 1;
  return `${cap(parts.join(' and '))} ${one ? 'was' : 'were'} left out: the report was too long to send whole.`;
}

export type Tone = 'quiet' | 'warn' | 'alarm';

/** "Reported · 2 of 3 claims checked": loud while some don't hold. */
function reportedLine(s: Subagent, limit: string): { text: string; tone: Tone } {
  const text = ['Reported', s.checked && checkedShort(s.checked), limit].filter(Boolean).join(' · ');
  return { text, tone: s.checked && s.checked.verified < s.checked.claims ? 'warn' : 'quiet' };
}

/** The line under a subagent's name: what it does now or how it ended, and how loud to say it. */
export function stateLine(s: Subagent): { text: string; tone: Tone } {
  const limit = s.limit && limitText(s.limit);
  switch (s.state) {
    case 'waiting': return { text: 'Waiting to start', tone: 'quiet' };
    case 'working': return { text: s.doing ? doingText(s.doing) : 'Starting', tone: 'quiet' };
    case 'reported': return reportedLine(s, limit);
    case 'failed': return { text: [limit, cap(s.error)].filter(Boolean).join(' · ') || 'Ended without a report', tone: 'alarm' };
    case 'stopped': return { text: 'Stopped before it ended', tone: 'warn' };
    case 'unknown': return { text: 'Its state isn’t known', tone: 'quiet' };
    default: return { text: humanized(s.state), tone: 'quiet' };
  }
}

/** What an unverified claim means, and why it is one, from what shaked found. */
export function unverifiedWhy(c: Claim): string {
  const failed = c.quotes.filter((q) => q.problem).length;
  const why = !c.quotes.length ? 'no evidence was given'
    : failed ? `${c.quotes.length === 1 ? 'its quote' : `${failed} of its ${c.quotes.length} quotes`} ${failed === 1 ? 'doesn’t' : 'don’t'} hold`
    : c.problem || 'it wasn’t checked';
  return `No proof in the record: ${why}.`;
}

/** Why one quote doesn't hold, as a sentence. */
export const quoteProblem = (q: Quote) => cap(q.problem);

const NEWS: Record<string, string> = { working: 'started', reported: 'reported back', failed: 'failed', stopped: 'was stopped' };

/** What a screen reader is told when subagents start or end: never each step. `before`: the states it was told last. */
export function news(before: string[], now: Subagent[]): string {
  const said = now.flatMap((s, at) => (s.state !== before[at] && Object.hasOwn(NEWS, s.state) ? [`${s.agent} ${NEWS[s.state]}.`] : []));
  return said.join(' ');
}
