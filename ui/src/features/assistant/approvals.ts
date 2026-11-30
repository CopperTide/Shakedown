// What a call that waits would do, in words the person decides on: what it is, the changes, what it
// deletes, and the facts shaked gives (where it starts from, what it may spend). Whatever the words
// don't cover is shown as it is.
import { plural } from '@/lib/plural';
import { asRecord } from '@/lib/record';
import type { Access, ToolItem } from '@/model/assistant';
import { type ChangeLine, changeLines } from './changes';
import { CALL, SENDS, STRICT, argumentsOf, callOf, strictArgumentsOf } from './external';
import { calledOperation, operationReads } from './operations';
import { controlTitle, toolTitle } from './toolTitles';

export interface Ask {
  access: Access;
  title: string;
  /** The button that agrees: the action itself. Null when the person can't agree: a call to a tool server whose arguments can't be shown. */
  action: string | null;
  /** What will happen, a line each. */
  facts: string[];
  /** The changes to agents, under a name when there is more than one set. */
  changes: { name: string | null; lines: ChangeLine[] }[];
  diff: string | null;
  /** The rest of the input, shown as it is when the words above don't cover it. */
  input: Record<string, unknown> | null;
  /** That it may lose the person's work. */
  warning: string | null;
  /** For a call to a tool server: all its arguments, as shaked's fact shows them (JSON, unreadable characters escaped). */
  sends: string | null;
  /** The same arguments with every right-to-left letter escaped, when shaked gives them: nothing can hide in the order. */
  strict: string | null;
}

type Input = Record<string, unknown>;
type Words = Pick<Ask, 'action' | 'facts'> & Partial<Pick<Ask, 'changes' | 'input' | 'sends' | 'strict'>>;

/** The deletes that keep the files, so that the last one can be taken back. */
const IN_TRASH = /^(worlds|scenarios|setups|experiments)_delete$/;
export const UNDO = 'You can undo your last delete in Settings, under Deleted files';

const int = (v: unknown, missing: number) => (typeof v === 'number' && v > 0 ? Math.round(v) : missing);
const list = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const from = (i: Input) => (i.at_step != null ? ` from step ${String(i.at_step)}` : '');

function one(changes: unknown): Ask['changes'] {
  const lines = changeLines(changes);
  return lines.length ? [{ name: null, lines }] : [];
}

function testFix(i: Input): Words {
  const runs = int(i.runs, 2);
  const why = typeof i.why === 'string' && i.why ? [`Why: ${i.why}`] : [];
  const starts = `Starts ${plural(runs, 'rerun')} with the fix and ${runs} without it${from(i)}`;
  return { action: `Start ${runs * 2} reruns`, facts: [...why, starts], changes: one(i.changes) };
}

function fork(i: Input): Words {
  const out = list(i.remove_disruptions);
  return {
    action: 'Start 1 rerun',
    facts: [`Starts 1 rerun${from(i)}`, ...(out.length ? [`Takes out: ${out.join(', ')}`] : [])],
    changes: one(i.changes),
  };
}

function start(i: Input): Words {
  return {
    action: 'Start 1 run',
    facts: ['Starts 1 run of the same task', ...(i.without_disruptions ? ['Leaves out its disruptions'] : [])],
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
    facts: [`Starts ${plural(total, 'run')}: ${each} each for ${plural(variants.length, 'changed team')} and the unchanged one`],
    changes: variants.map(variant),
  };
}

const only = (input: Input, ...keys: string[]) => Object.keys(input).every((k) => keys.includes(k));

export const CHECK_GIT = 'Contacts the repository and shows what would be imported. Nothing is imported yet.';

/** Operations whose words don't follow from what they may do. `confirmed`: the call says the person agreed. */
const SPECIAL: Record<string, (input: Input, id: string, confirmed: boolean) => Words> = {
  worlds_data_delete: (input, id) => ({ action: 'Delete', facts: [`Deletes ${String(input.path)} from world ${id}`], input: only(input, 'id', 'path') ? null : input }),
  experiments_deploy: (input) => ({ action: 'Start its runs', facts: [], input: only(input, 'id') ? null : input }),
  runs_export: (input) => ({
    action: 'Send', input,
    facts: [input.target_id ? 'Sends the run’s data to one observability target' : 'Sends the run’s data to every observability target that is set up'],
  }),
  project_export: (input) => ({ action: 'Export', facts: ['Reads all project files and gives them to the model'], input }),
  // shaked lists the items it adds.
  project_example: (input) => ({ action: 'Add', facts: [], input }),
  // Without `confirm` it only reads the repository's plan; the confirmed call imports it.
  project_import_git: (input, _id, confirmed) => (confirmed ? { action: 'Import', facts: [], input } : { action: 'Check the repository', facts: [CHECK_GIT], input }),
  // shaked names the run, its status and its spending limit.
  runs_control: (input) => ({ action: controlTitle(input), facts: [], input: only(input, 'id', 'action') ? null : input }),
  // The diff is the whole change; what it was checked against is shaked's to keep.
  kit_save: () => ({ action: 'Save', facts: [] }),
  kit_delete: () => ({ action: 'Delete', facts: [] }),
};

/** A delete names what goes; an edit has its diff, else its input is shown. */
const BY_ACCESS: Record<Access, (input: Input, id: string, name: string, hasDiff: boolean) => Words> = {
  delete: (input, id, name) => {
    const onlyId = id !== '' && Object.keys(input).length === 1;
    return { action: 'Delete', facts: [id ? `Deletes ${id}` : 'Deletes what is named here:', ...(IN_TRASH.test(name) ? [UNDO] : [])], input: onlyId ? null : input };
  },
  edit: (input, _id, name, hasDiff) => ({ action: operationReads(name) ? 'Read' : 'Apply', facts: [], input: hasDiff ? null : input }),
  spend: (input) => ({ action: 'Start', facts: ['It may cost money'], input }),
  // shaked lists each step in the facts, with the control, its row and the page.
  app: (input, _id, name) => {
    const steps = list(input.steps).length;
    return { action: name === 'app_open' ? 'Open the page' : steps > 1 ? `Do ${steps} steps` : 'Do it', facts: [], input };
  },
  external: (input) => ({ action: 'Send', facts: [LEAVES], input }),
};

/** What every call to a tool server is told: what it sends is out of Shakedown's hands. */
export const LEAVES = 'What it sends leaves Shakedown: the server gets all of it, and its answer goes to the model.';
/** Said when shaked's fact with the arguments is missing: the raw input is never shown in its place. */
export const NO_ARGUMENTS = 'The arguments it would send can’t be shown. Say no, and ask for the call again.';

/**
 * A call to a tool server: shaked's facts name the tool, the server and its address; the arguments
 * are shown whole, however long, only as shaked escapes them, and again with every right-to-left
 * letter escaped when shaked gives that too. Without them nothing can be agreed to: a yes would
 * send what the person never saw.
 */
function calling(t: ToolItem): Words {
  const { server } = callOf(t.input);
  const sends = argumentsOf(t);
  if (sends === null) return { action: null, facts: [NO_ARGUMENTS, LEAVES], sends, strict: null, input: null };
  return { action: server ? `Send to ${server}` : 'Send', facts: [LEAVES], sends, strict: strictArgumentsOf(t), input: null };
}

/** What the card says when the page holds work the person could lose. */
export const UNSAVED_WARNING = 'You have unsaved changes on this page. They may be lost.';

/** An operation, by what it may do. `confirm` says that the person agreed, so it isn't shown as input. */
function operation(t: ToolItem, approval: NonNullable<ToolItem['approval']>): Words {
  const { name, args } = t.name === 'use_operation' ? calledOperation(t.input) : { name: t.name, args: asRecord(t.input) };
  const { confirm, ...input } = args;
  const id = typeof input.id === 'string' ? input.id : '';
  const words = Object.hasOwn(SPECIAL, name) ? SPECIAL[name](input, id, confirm === true)
    : (BY_ACCESS[approval.access] ?? BY_ACCESS.edit)(input, id, name, !!approval.diff);
  return Object.keys(input).length ? words : { ...words, input: null };
}

/** The tools that start runs, and the fields their words, title and facts cover. */
const STARTS: Record<string, { words: (i: Input) => Words; covered: string[] }> = {
  test_fix: { words: testFix, covered: ['branch', 'at_step', 'changes', 'why', 'runs'] },
  runs_fork: { words: fork, covered: ['id', 'at_step', 'changes', 'remove_disruptions'] },
  runs_start: { words: start, covered: ['like', 'changes', 'without_disruptions', 'max_cost_usd'] },
  experiments_start: { words: experiment, covered: ['like', 'variants', 'runs', 'max_cost_usd', 'name'] },
};

function starting({ words, covered }: (typeof STARTS)[string], input: Input): Words {
  const rest = Object.entries(input).filter(([key]) => !covered.includes(key));
  return { ...words(input), input: rest.length ? Object.fromEntries(rest) : null };
}

/**
 * What the person is asked about a call that waits; null when nothing is asked. `unsaved`: the page
 * holds work they could lose, so a call on it warns even if shaked's facts don't.
 */
export function askOf(t: ToolItem, unsaved = false): Ask | null {
  if (!t.approval) return null;
  const words = t.name === CALL ? calling(t) : Object.hasOwn(STARTS, t.name) ? starting(STARTS[t.name], asRecord(t.input)) : operation(t, t.approval);
  const given = t.approval.facts ?? [];
  const drawn = (f: string) => (words.sends != null && f.startsWith(SENDS)) || (words.strict != null && f.startsWith(STRICT));
  const shown = (f: string) => f !== UNSAVED_WARNING && !drawn(f);
  // A call to a server says first where it goes, then that it leaves.
  const facts = t.name === CALL ? [...given.filter(shown), ...words.facts] : [...words.facts, ...given.filter(shown)];
  return {
    access: t.approval.access, title: toolTitle(t), changes: [], diff: t.approval.diff || null, sends: null, strict: null, ...words, facts,
    ...onPage(t.approval.access, given, words.input ?? null, unsaved),
  };
}

/** On the person's page, shaked's facts list each step, and the warning of lost work stands apart. */
function onPage(access: Access, given: string[], input: Ask['input'], unsaved: boolean): Pick<Ask, 'input' | 'warning'> {
  if (access !== 'app') return { input, warning: null };
  return { input: given.length ? null : input, warning: unsaved || given.includes(UNSAVED_WARNING) ? UNSAVED_WARNING : null };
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
