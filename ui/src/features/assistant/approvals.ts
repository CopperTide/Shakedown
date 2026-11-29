// What a call that waits would do, in words the person decides on: what it is, how many runs it
// starts, the spending limit, the changes and what it deletes.
import { usd } from '@/lib/format';
import { plural } from '@/lib/plural';
import { asRecord } from '@/lib/record';
import type { Access, ToolItem } from '@/model/assistant';
import { type ChangeLine, changeLines } from './changes';
import { calledOperation } from './operations';
import { toolTitle } from './toolTitles';

export interface Ask {
  access: Access;
  title: string;
  /** The button that agrees: the action itself. */
  action: string;
  /** What will happen, a line each. */
  facts: string[];
  /** The changes to agents, under a name when there is more than one set. */
  changes: { name: string | null; lines: ChangeLine[] }[];
  diff: string | null;
  /** The rest of the input, shown as it is when the words above don't cover it. */
  input: Record<string, unknown> | null;
  /** An experiment file whose own settings say how many runs start and what they may cost. */
  experiment: string | null;
}

type Input = Record<string, unknown>;
type Words = Pick<Ask, 'action' | 'facts'> & Partial<Pick<Ask, 'changes' | 'input' | 'experiment'>>;

/** The deletes that keep the files, so that the last one can be taken back. */
const IN_TRASH = /^(worlds|scenarios|setups|experiments)_delete$/;
export const UNDO = 'You can undo your last delete in Settings, under Deleted files';

export const NO_LIMIT = 'No spending limit set';

const int = (v: unknown, missing: number) => (typeof v === 'number' && v > 0 ? Math.round(v) : missing);
const list = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const from = (i: Input) => (i.at_step != null ? ` from step ${String(i.at_step)}` : '');

/** The limit in words; with `runs`, it holds for each of them. */
function limit(v: unknown, runs = 1): string {
  if (typeof v !== 'number') return NO_LIMIT;
  return runs > 1 ? `Spends at most ${usd(v)} a run, ${usd(v * runs)} in total` : `Spends at most ${usd(v)}`;
}

function one(changes: unknown): Ask['changes'] {
  const lines = changeLines(changes);
  return lines.length ? [{ name: null, lines }] : [];
}

function testFix(i: Input): Words {
  const runs = int(i.runs, 2);
  const why = typeof i.why === 'string' && i.why ? [`Why: ${i.why}`] : [];
  const starts = `Starts ${plural(runs, 'rerun')} with the fix and ${runs} without it${from(i)}`;
  return { action: `Start ${runs * 2} reruns`, facts: [...why, starts, NO_LIMIT], changes: one(i.changes) };
}

function fork(i: Input): Words {
  const out = list(i.remove_disruptions);
  return {
    action: 'Start 1 rerun',
    facts: [`Starts 1 rerun${from(i)}`, ...(out.length ? [`Takes out: ${out.join(', ')}`] : []), NO_LIMIT],
    changes: one(i.changes),
  };
}

function start(i: Input): Words {
  return {
    action: 'Start 1 run',
    facts: ['Starts 1 run of the same task', ...(i.without_disruptions ? ['Leaves out its disruptions'] : []), limit(i.max_cost_usd)],
    changes: one(i.changes),
  };
}

/** A changed team: its agents' changes, the agents left out and how it runs. */
function variant(v: unknown, n: number): Ask['changes'][number] {
  const { name, changes, remove_agents, runner } = asRecord(v);
  const lines = [...changeLines(changes), ...list(remove_agents).map((a) => ({ agent: String(a), what: 'leave out' }))];
  if (runner) lines.push({ agent: 'Team', what: `runs as ${String(runner)}` });
  return { name: typeof name === 'string' ? name : `Variant ${n + 1}`, lines };
}

/** Every team runs the same number of times, the unchanged one too. */
function experiment(i: Input): Words {
  const variants = list(i.variants);
  const each = int(i.runs, 3);
  const total = (variants.length + 1) * each;
  return {
    action: `Start ${plural(total, 'run')}`,
    facts: [`Starts ${plural(total, 'run')}: ${each} each for ${plural(variants.length, 'changed team')} and the unchanged one`, limit(i.max_cost_usd, total)],
    changes: variants.map(variant),
  };
}

/** A delete names what goes; an edit has its diff, else its input is shown; what costs money says its limit. */
const BY_ACCESS: Record<Access, (input: Input, id: string, name: string, hasDiff: boolean) => Words> = {
  delete: (input, id, name) => {
    const onlyId = id !== '' && Object.keys(input).length === 1;
    return { action: 'Delete', facts: [id ? `Deletes ${id}` : 'Deletes what is named here:', ...(IN_TRASH.test(name) ? [UNDO] : [])], input: onlyId ? null : input };
  },
  edit: (input, _id, _name, hasDiff) => ({ action: 'Apply', facts: [], input: hasDiff ? null : input }),
  spend: (input, id, name) => (name === 'experiments_deploy' && id
    ? { action: 'Start its runs', facts: [], experiment: id }
    : { action: 'Start', facts: [limit(input.max_cost_usd)], input }),
};

/** An operation, by what it may do. `confirm` only says that the person agreed. */
function operation(t: ToolItem, approval: NonNullable<ToolItem['approval']>): Words {
  const { name, args } = t.name === 'use_operation' ? calledOperation(t.input) : { name: t.name, args: asRecord(t.input) };
  const { confirm: _confirm, ...input } = args;
  const id = typeof input.id === 'string' ? input.id : '';
  const words = (BY_ACCESS[approval.access] ?? BY_ACCESS.edit)(input, id, name, !!approval.diff);
  return Object.keys(input).length ? words : { ...words, input: null };
}

const WORDS: Record<string, (i: Input) => Words> = { test_fix: testFix, runs_fork: fork, runs_start: start, experiments_start: experiment };

/** What the person is asked about a call that waits; null when nothing is asked. */
export function askOf(t: ToolItem): Ask | null {
  if (!t.approval) return null;
  const words = Object.hasOwn(WORDS, t.name) ? WORDS[t.name](asRecord(t.input)) : operation(t, t.approval);
  return { access: t.approval.access, title: toolTitle(t), changes: [], input: null, experiment: null, diff: t.approval.diff || null, ...words };
}

export type DiffKind = 'add' | 'remove' | 'hunk' | 'same';

/** A unified diff's lines, each with what it is. */
export function diffLines(diff: string): { kind: DiffKind; text: string }[] {
  const kindOf = (l: string): DiffKind => {
    if (/^(@@|\+\+\+ |--- )/.test(l)) return 'hunk';
    return l.startsWith('+') ? 'add' : l.startsWith('-') ? 'remove' : 'same';
  };
  return diff.replace(/\n$/, '').split('\n').map((text) => ({ kind: kindOf(text), text }));
}
