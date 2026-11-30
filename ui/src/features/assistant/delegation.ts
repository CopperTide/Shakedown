// A `delegate` call as the page draws it: one entry per subagent, from its row while it works and
// from its result once it ended. Each field is read on its own, so a call from an older shaked, a
// state this page doesn't know, or a result cut to text still draws.
import { plural } from '@/lib/plural';
import { asRecord } from '@/lib/record';
import { path } from '@/lib/url';
import type { RunSummary } from '@/model/types';
import type { ToolItem } from '@/model/assistant';
import { humanized } from './operations';
import { toolTitle } from './toolTitles';

type Obj = Record<string, unknown>;
const str = (v: unknown) => (typeof v === 'string' ? v : '');
const num = (v: unknown) => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const list = (v: unknown): Obj[] => (Array.isArray(v) ? v.map(asRecord) : []);
const strings = (v: unknown): string[] => (Array.isArray(v) ? v.filter((s): s is string => typeof s === 'string' && !!s.trim()) : []);
/** The first letter in upper case: shaked's reasons are written to go after a colon. */
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

export const DELEGATE = 'delegate';

/** A quote and the step it is from. `problem`: why it doesn't hold, as shaked found it. */
export interface Quote { branch: string; step: number | null; quote: string; problem: string }
/** `verified` only when shaked says so; `problem`: why a claim without evidence isn't. */
export interface Claim { claim: string; verified: boolean; problem: string; evidence: Quote[] }
export interface Report { answer: string; claims: Claim[]; openQuestions: string[] }

/** One subagent. `state` is shaked's word, also one this page doesn't know. */
export interface Subagent {
  agent: string; task: string; state: string; steps: number | null; cost: number | null; doing: string;
  report: Report | null; limit: string; error: string; found: string;
}

/** `cut`: the result came as text, too long to send whole, so only the rows are known. */
export interface Delegation { subagents: Subagent[]; cut: boolean }

/** States after which a subagent does nothing more. */
const OPEN = new Set(['waiting', 'working']);
export const isOpen = (state: string) => OPEN.has(state);

function quoteOf(q: Obj): Quote {
  return { branch: str(q.branch), step: num(q.step), quote: str(q.quote), problem: str(q.problem) };
}

function claimOf(c: Obj): Claim {
  return { claim: str(c.claim), verified: c.verified === true, problem: str(c.problem), evidence: list(c.evidence).map(quoteOf) };
}

function reportOf(v: unknown): Report | null {
  if (!v || typeof v !== 'object') return null;
  const r = asRecord(v);
  const claims = list(r.claims).map(claimOf).filter((c) => c.claim);
  return { answer: str(r.answer), claims, openQuestions: strings(r.open_questions) };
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
  const count = Math.max(rows.length, results.length, tasks.length);
  const subagents = Array.from({ length: count }, (_, at): Subagent => {
    const [row, result, task] = [rows[at] ?? {}, results[at] ?? {}, tasks[at] ?? {}];
    const pick = (key: string) => str(row[key]) || str(result[key]) || str(task[key]);
    return {
      agent: pick('agent') || 'subagent', task: pick('task'), state: stateOf(row, result, callOpen),
      steps: num(row.steps) ?? num(result.steps), cost: num(row.cost_usd) ?? num(asRecord(result.usage).cost_usd),
      doing: callOpen ? str(row.doing) : '', report: reportOf(result.report),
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
  calls: 'Used all its model calls', cost: 'Reached its cost limit', time: 'Ran out of time', question: 'The question reached its own limit',
};
export const limitText = (limit: string) => (Object.hasOwn(LIMITS, limit) ? LIMITS[limit] : `Reached a limit (${limit})`);

export const unverified = (r: Report | null) => (r ? r.claims.filter((c) => !c.verified).length : 0);

/** "3 claims, 1 unverified". */
export function claimsText(r: Report): string {
  if (!r.claims.length) return 'no claims';
  const open = unverified(r);
  return `${plural(r.claims.length, 'claim')}${open ? `, ${open} unverified` : ''}`;
}

export type Tone = 'quiet' | 'warn' | 'alarm';

/** The line under a subagent's name: what it does now or how it ended, and how loud to say it. */
export function stateLine(s: Subagent): { text: string; tone: Tone } {
  const limit = s.limit && limitText(s.limit);
  switch (s.state) {
    case 'waiting': return { text: 'Waiting to start', tone: 'quiet' };
    case 'working': return { text: s.doing ? doingText(s.doing) : 'Starting', tone: 'quiet' };
    case 'reported': {
      const text = [s.report ? `Reported · ${claimsText(s.report)}` : 'Reported', limit].filter(Boolean).join(' · ');
      return { text, tone: unverified(s.report) ? 'warn' : 'quiet' };
    }
    case 'failed': return { text: [limit, cap(s.error)].filter(Boolean).join(' · ') || 'Ended without a report', tone: 'alarm' };
    case 'stopped': return { text: 'Stopped before it ended', tone: 'warn' };
    case 'unknown': return { text: 'Its state isn’t known', tone: 'quiet' };
    default: return { text: humanized(s.state), tone: 'quiet' };
  }
}

/** What an unverified claim means, and why it is one, from what shaked found. */
export function unverifiedWhy(c: Claim): string {
  const failed = c.evidence.filter((q) => q.problem).length;
  const why = !c.evidence.length ? 'no evidence was given'
    : failed ? `${c.evidence.length === 1 ? 'its quote' : `${failed} of its ${c.evidence.length} quotes`} ${failed === 1 ? 'was' : 'were'} not found in the step named`
    : c.problem || 'it wasn’t checked';
  return `No proof in the record: ${why}.`;
}

/** Why one quote doesn't hold, as a sentence. */
export const quoteProblem = (q: Quote) => cap(q.problem);

/** The branches its quotes name, to find their runs. */
export function quotedBranches(subagents: Subagent[]): string[] {
  const all = subagents.flatMap((s) => s.report?.claims.flatMap((c) => c.evidence.map((q) => q.branch)) ?? []);
  return [...new Set(all.filter(Boolean))].sort();
}

/** Each branch's run: a step's page needs both. */
export const runOfBranch = (runs: RunSummary[]) => new Map(runs.flatMap((r) => (r.branches ?? []).map((b) => [b.id, r.id] as const)));

/** The page of a quote's step, as the diagnosis card links its evidence; null while its run isn't known. */
export function stepPage(q: Quote, runs: Map<string, string>): string | null {
  const run = runs.get(q.branch);
  return run && q.step !== null ? `${path`/runs/${run}/${q.branch}`}?step=${q.step}` : null;
}

const NEWS: Record<string, string> = { working: 'started', reported: 'reported back', failed: 'failed', stopped: 'was stopped' };

/** What a screen reader is told when subagents start or end: never each step. `before`: the states it was told last. */
export function news(before: string[], now: Subagent[]): string {
  const said = now.flatMap((s, at) => (s.state !== before[at] && Object.hasOwn(NEWS, s.state) ? [`${s.agent} ${NEWS[s.state]}.`] : []));
  return said.join(' ');
}
