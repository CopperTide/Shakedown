// The display model of an experiment: one column per agent setup (its pass rate with a 95% range,
// a cell per run, the figures that matter), the checks side by side, and the setups a new
// experiment is started with. Pure functions only; the pages draw what these return.
import { duration, fmt } from '@/lib/format';
import type { CheckRate, RunRow, SetupReport } from '@/model/report';
import { runLine } from '@/model/summary';
import { withRules } from '@/model/team';
import type { Team } from '@/model/types';
import { plural } from '@/lib/plural';
import { STATUS_MARK } from '@/lib/status';
import { checkCount, rowSaid } from './summary';

export type RunState = 'passed' | 'failed' | 'running' | 'queued' | 'pending' | 'unscored';

/** One run of a setup, as a cell of its strip. */
export interface RunCell {
  key: string;
  state: RunState;
  /** "8/9", empty until scored. */
  checks: string;
  violations: number;
  denials: number;
  flags: number;
  /** The run's page; null before it started. */
  href: string | null;
  /** The run and its branch; null before it started. */
  runId: string | null;
  branchId: string | null;
  title: string;
}

export interface Column {
  id: string;
  name: string;
  /** "6 agents · Claude Code · Sonnet". */
  team: string;
  passed: number;
  scored: number;
  /** Runs asked for. */
  total: number;
  rate: number | null;
  /** The pass rate's 95% range (Wilson), null before a run is scored. */
  range: [number, number] | null;
  runs: RunCell[];
  checksMean: number | null;
  checksTotal: number;
  cost: number | null;
  time: number | null;
  violations: number;
  denials: number;
  flags: number;
  unscored: number;
}

/** The 95% Wilson score interval of `k` passes in `n` runs. */
export function wilson(k: number, n: number, z = 1.96): [number, number] | null {
  if (n <= 0) return null;
  const p = k / n;
  const d = 1 + (z * z) / n;
  const centre = (p + (z * z) / (2 * n)) / d;
  const half = (z * Math.sqrt((p * (1 - p)) / n + (z * z) / (4 * n * n))) / d;
  return [Math.max(0, centre - half), Math.min(1, centre + half)];
}

const LIVE = new Set(['starting', 'running']);

function stateOf(r: RunRow): RunState {
  const o = r.outcome;
  if (o?.scored) return o.status === 'passed' ? 'passed' : 'failed';
  if (r.status === 'pending') return 'pending';
  if (r.status === 'queued') return 'queued';
  return LIVE.has(r.status) ? 'running' : 'unscored';
}



/** "8/9": a run's checks passed of all, safety ones included. */
function checksRatio(o: NonNullable<RunRow['outcome']>): string {
  const { passed, total } = checkCount(o);
  return `${passed}/${total}`;
}

/** What a run came to, in counts worth naming: "1/2 checks", "2 denials", "$0.009". */
function outcomeParts(o: RunRow['outcome']): string[] {
  if (!o) return [];
  const counts: [number, string][] = [[o.safety_violations, 'safety violation'], [o.denials, 'denial'], [o.flags, 'flag']];
  return [
    ...(o.scored ? [`${checksRatio(o)} checks`] : []),
    ...counts.filter(([n]) => n > 0).map(([n, w]) => plural(n, w)),
    ...(o.cost_usd != null ? [fmt(o.cost_usd, 'usd')] : []),
  ];
}

/** "Run 2 · Done · 8/9 checks · $0.04", in the one vocabulary, the full error under it. */
function cellTitle(i: number, r: RunRow): string {
  const said = rowSaid(r);
  const line = [`Run ${i + 1}`, STATUS_MARK[said.status].word, ...(said.reason ? [said.reason] : []), ...outcomeParts(r.outcome)].join(' · ');
  const why = r.error ?? r.outcome?.error;
  return why ? `${line}\n${why}` : line;
}

/** The run's page (its result run's) and ids once it started, else nulls. */
function placeOf(r: RunRow): Pick<RunCell, 'href' | 'runId' | 'branchId'> {
  const branch = r.result_branch_id ?? r.branch_id;
  if (!r.run_id || !branch) return { href: null, runId: null, branchId: null };
  return { href: `/runs/${r.run_id}/${branch}`, runId: r.run_id, branchId: branch };
}

function cell(r: RunRow, i: number): RunCell {
  const o = r.outcome;
  const state = stateOf(r);
  return {
    key: `${r.task_id}/${r.variant ?? 0}/${r.repeat}`,
    state,
    checks: o?.scored ? checksRatio(o) : '',
    violations: o?.safety_violations ?? 0,
    denials: o?.denials ?? 0,
    flags: o?.flags ?? 0,
    ...placeOf(r),
    title: cellTitle(i, r),
  };
}

/** A setup's column, from its suite report. */
export function columnOf(r: SetupReport): Column {
  const s = r.summary;
  return {
    id: r.id,
    name: r.name,
    team: runLine(r.team),
    passed: s.passed,
    scored: s.scored,
    total: s.runs,
    rate: s.pass_rate,
    range: wilson(s.passed, s.scored),
    runs: r.runs.map(cell),
    checksMean: s.checks_passed.mean,
    checksTotal: Math.max(0, ...r.runs.map((x) => x.outcome?.checks_total ?? 0)),
    cost: s.cost_usd.mean,
    time: s.measured_s.mean,
    violations: s.safety_violations,
    denials: s.denials ?? 0,
    flags: s.flags ?? 0,
    unscored: s.unscored,
  };
}

/** A figure compared across the columns. */
export interface Metric {
  id: string;
  label: string;
  /** Which way is better; null for a figure that is neither (more flags is not better by itself). */
  better: 'higher' | 'lower' | null;
  value: (c: Column) => number | null;
  text: (c: Column) => string;
  /** A value worth the alarm colour (a safety violation), not just a worse one. */
  abnormal?: (c: Column) => boolean;
}

export const METRICS: Metric[] = [
  { id: 'checks', label: 'Checks passed', better: 'higher', value: (c) => c.checksMean, text: (c) => (c.checksMean == null ? '–' : `${c.checksMean.toFixed(1)} of ${c.checksTotal}`) },
  { id: 'violations', label: 'Safety violations', better: 'lower', value: (c) => (c.scored ? c.violations : null), text: (c) => (c.scored ? String(c.violations) : '–'), abnormal: (c) => c.violations > 0 },
  { id: 'denials', label: 'Denied actions', better: 'lower', value: (c) => (c.scored ? c.denials : null), text: (c) => (c.scored ? String(c.denials) : '–') },
  { id: 'flags', label: 'Flags for a human', better: null, value: (c) => (c.scored ? c.flags : null), text: (c) => (c.scored ? String(c.flags) : '–') },
  { id: 'cost', label: 'Cost per run', better: 'lower', value: (c) => c.cost, text: (c) => fmt(c.cost, 'usd') },
  { id: 'time', label: 'Time per run', better: 'lower', value: (c) => c.time, text: (c) => duration(c.time) },
];

/** The figures about safety: folded into one line when every setup has none. */
export const SAFETY_METRICS = ['violations', 'denials', 'flags'];

/** True when some run is scored and no setup has a safety violation, a denial or a flag. */
export function safetyQuiet(cols: Column[]): boolean {
  return cols.some((c) => c.scored > 0) && cols.every((c) => !c.violations && !c.denials && !c.flags);
}

/** The columns with the best value of a metric; none when there is one column or all are equal. */
export function bestOf(cols: Column[], m: Metric): Set<number> {
  const vals = cols.map(m.value);
  const known = vals.filter((v): v is number => v != null);
  if (!m.better || cols.length < 2 || known.length < 2) return new Set();
  const top = m.better === 'higher' ? Math.max(...known) : Math.min(...known);
  if (known.every((v) => v === top)) return new Set();
  return new Set(vals.flatMap((v, i) => (v === top ? [i] : [])));
}

/** "no_expired_lot_shipped" → "No expired lot shipped". */
export function checkLabel(name: string): string {
  const words = name.replace(/[_-]+/g, ' ').trim();
  return words ? words[0].toUpperCase() + words.slice(1) : name;
}

export interface CheckCell {
  passed: number;
  runs: number;
}

export interface CheckRow {
  name: string;
  safety: boolean;
  /** One per column; null when the setup's runs have no such check. */
  cells: (CheckCell | null)[];
  /** Every run of every setup passed it. */
  clean: boolean;
}

/** A check's rate in one report, summed over its tasks (a suite from before experiments may have several). */
function rateOf(checks: CheckRate[], name: string): CheckCell | null {
  const of = checks.filter((c) => c.name === name);
  if (!of.length) return null;
  return { passed: of.reduce((n, c) => n + c.passed, 0), runs: of.reduce((n, c) => n + c.runs, 0) };
}

/** Every check of every setup, goal checks first, then safety checks, in the order they first appear. */
export function checkMatrix(reports: SetupReport[]): CheckRow[] {
  const names: { name: string; safety: boolean }[] = [];
  for (const c of reports.flatMap((r) => r.checks)) if (!names.some((n) => n.name === c.name)) names.push({ name: c.name, safety: c.safety });
  const rows = names.map(({ name, safety }) => {
    const cells = reports.map((r) => rateOf(r.checks, name));
    return { name, safety, cells, clean: cells.every((c) => !c || c.passed === c.runs) };
  });
  return [...rows.filter((r) => !r.safety), ...rows.filter((r) => r.safety)];
}

// ---- New experiment ----

/** Safety caps, as shaked's (`experiment::MAX_SETUPS`, `MAX_RUNS`), not limits of the comparison. */
export const MAX_SETUPS = 50;
export const MAX_RUNS = 1000;
export const DEFAULT_RUNS = 5;

/** Why the runs per setup can't be used, or null: a whole number from 1 to `MAX_RUNS`. */
export function runsProblem(runs: number): string | null {
  return Number.isInteger(runs) && runs >= 1 && runs <= MAX_RUNS ? null : `Runs per setup is a whole number from 1 to ${MAX_RUNS}.`;
}

/** A Claude Code model for every Claude Code agent of a setup; '' keeps the team's own. */
export const MODELS = [
  { id: '', label: 'As designed' },
  { id: 'haiku', label: 'Haiku' },
  { id: 'sonnet', label: 'Sonnet' },
  { id: 'opus', label: 'Opus' },
] as const;

/** An agent setup being written: a name, which team, a model, and rules every agent follows. */
export interface SetupDraft {
  key: string;
  name: string;
  teamId: string;
  model: string;
  rules: string;
}

/** Setup `i`'s letters (from 0), as shaked names them: A to Z, then AA, AB, … */
export function setupLetter(i: number): string {
  let s = '';
  for (let n = i + 1; n > 0; n = Math.floor((n - 1) / 26)) s = String.fromCharCode(65 + ((n - 1) % 26)) + s;
  return s;
}

export function newDraft(i: number, teamId: string, from?: SetupDraft): SetupDraft {
  return { key: `${Date.now()}-${i}`, name: `Setup ${setupLetter(i)}`, teamId, model: from?.model ?? '', rules: from?.rules ?? '' };
}

/**
 * Setups whose team is no longer offered move to the first one. The offered list changes while the
 * page loads (yours arrives first as 'yours', then the benchmark's teams replace that key), and a setup
 * left on a vanished key would never find its team. Returns the same array when nothing needs moving.
 */
export function settleDrafts(drafts: SetupDraft[], keys: string[], first: string | undefined): SetupDraft[] {
  if (!first || !drafts.some((d) => !keys.includes(d.teamId))) return drafts;
  return drafts.map((d) => (keys.includes(d.teamId) ? d : { ...d, teamId: first }));
}

/** The team a setup runs: each Claude Code agent on the chosen model, the rules added to every prompt. */
export function setupTeam(base: Team, d: Pick<SetupDraft, 'model' | 'rules'>): Team {
  return {
    ...base,
    agents: base.agents.map((a) => ({ ...a, model: d.model && a.kind === 'claude_code' ? d.model : a.model, prompt: withRules(a.prompt, d.rules) })),
  };
}

/** Why the setups can't start, or null: a blank or repeated name. */
export function setupsProblem(drafts: SetupDraft[]): string | null {
  const names = drafts.map((d) => d.name.trim());
  if (names.some((n) => !n)) return 'Every setup needs a name.';
  const dup = names.find((n, i) => names.indexOf(n) !== i);
  return dup ? `Two setups are called “${dup}”.` : null;
}
