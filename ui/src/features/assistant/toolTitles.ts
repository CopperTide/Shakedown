// Each call in a few words. One that only looks or shows says how far it is: "Open Runs" while it
// waits or when it didn't work, "Opening Runs", "Opened Runs". One that acts is named by its
// action, whatever came of it.
import { plural } from '@/lib/plural';
import { asRecord } from '@/lib/record';
import type { ToolItem, ToolState } from '@/model/assistant';
import { calledOperation, isOperation, operationReads, operationTitle } from './operations';
import { pageLabel } from './screen/pages';

type Input = Record<string, unknown>;
/** The verbs that say how far a call is. */
const FORMS = {
  Read: ['Reading', 'Read'], List: ['Listing', 'Listed'], Search: ['Searching', 'Searched'], Compare: ['Comparing', 'Compared'],
  Check: ['Checking', 'Checked'], Query: ['Querying', 'Queried'], Wait: ['Waiting', 'Waited'], Open: ['Opening', 'Opened'],
  Show: ['Showing', 'Showed'], Load: ['Loading', 'Loaded'], 'Look up': ['Looking up', 'Looked up'],
  'Look at': ['Looking at', 'Looked at'], 'Look into': ['Looking into', 'Looked into'], Ask: ['Asking', 'Asked'],
} as const;
type Verb = keyof typeof FORMS;
/** A verb that says how far the call is, and the rest; one text when it is always the same. */
type Title = string | [verb: Verb, rest: string];

function inState([verb, rest]: [Verb, string], state: ToolState): string {
  const [doing, did] = FORMS[verb];
  return `${state === 'running' ? doing : state === 'done' ? did : verb} ${rest}`;
}

const num = (v: unknown): number | null => (typeof v === 'number' ? v : typeof v === 'string' && /^\d+$/.test(v) ? Number(v) : null);
const str = (v: unknown) => (typeof v === 'string' ? v : '');
const count = (v: unknown) => (Array.isArray(v) ? v.length : 0);

const MAX_QUOTED = 60;
/** A few words in quotes. */
function quoted(v: unknown): string {
  const text = str(v).replace(/\s+/g, ' ').trim();
  return `“${text.length > MAX_QUOTED ? `${text.slice(0, MAX_QUOTED)}…` : text}”`;
}

const going = (rest: string, verb: Verb = 'Read'): Title => [verb, rest];

function steps(i: Input): string {
  const [from, to] = [num(i.from), num(i.to)];
  const agent = str(i.agent) && ` of ${str(i.agent)}`;
  if (from !== null && from === to) return `step ${from}${agent}`;
  if (from !== null && to !== null) return `steps ${from} to ${to}${agent}`;
  if (from !== null) return `the steps from ${from} on${agent}`;
  return to !== null ? `the steps up to ${to}${agent}` : `the steps${agent || ' of the run'}`;
}

function docLines(i: Input): string {
  const [from, lines] = [num(i.from), num(i.lines)];
  const name = str(i.file).split('/').pop() || 'the docs';
  return lines !== null ? `${name}, lines ${from ?? 1} to ${(from ?? 1) + lines - 1}` : from !== null ? `${name} from line ${from}` : name;
}

const atStep = (i: Input) => (num(i.at_step) !== null ? ` from step ${num(i.at_step)}` : '');

/** A page by its name ("Runs"), else by its path. */
function pageNamed(v: unknown): string {
  const path = str(v);
  if (!path) return 'a page';
  const label = pageLabel(path);
  return label === 'This page' ? path : label;
}
const waitedFor = (i: Input) => (i.experiment ? 'the experiment' : count(i.branches) ? plural(count(i.branches), 'run') : 'the runs');

/** What a save or a delete of the kit is of: "skill check-refunds", "subagent tracer", the memory. */
function kitPart(i: Input): string {
  const name = str(i.name);
  if (i.kind === 'memory') return 'the assistant’s memory';
  return [i.kind === 'agent' ? 'subagent' : 'skill', name].filter(Boolean).join(' ');
}

/** Who a `delegate` call asks: the subagent by name when there is one, else how many. */
function asked(i: Input): string {
  const tasks = Array.isArray(i.tasks) ? i.tasks.map((t) => str(asRecord(t).agent)) : [];
  return tasks.length === 1 && tasks[0] ? tasks[0] : tasks.length ? plural(tasks.length, 'subagent') : 'subagents';
}

const CONTROLS: Record<string, string> = { pause: 'Pause', resume: 'Resume', stop: 'Stop' };
/** "Pause the run": what `runs_control` does to a live run. */
export const controlTitle = (i: Input) => `${Object.hasOwn(CONTROLS, str(i.action)) ? CONTROLS[str(i.action)] : 'Steer'} the run`;

const TITLES: Record<string, (i: Input) => Title> = {
  runs_list: (i) => going(`${[str(i.status), 'runs'].filter(Boolean).join(' ')}${str(i.task) && ` of task ${str(i.task)}`}`, 'List'),
  runs_overview: () => going('the overview of the run'),
  runs_steps: (i) => going(steps(i)),
  runs_find: (i) => going(`the run for ${quoted(i.query)}`, 'Search'),
  runs_state: () => going('what a system held'),
  runs_compare: () => going('two runs', 'Compare'),
  experiments_results: () => going('the results of the experiment'),
  docs_search: (i) => going(`the docs for ${quoted(i.query)}`, 'Search'),
  docs_read: (i) => going(docLines(i)),
  read_run: () => going('the whole run'),
  wait_for_runs: (i) => going(`for ${waitedFor(i)}`, 'Wait'),
  find_operations: (i) => going(`how to ${quoted(i.query)}`, 'Look up'),
  runs_start: () => 'Start a run',
  runs_fork: (i) => `Rerun${atStep(i)}`,
  experiments_start: (i) => (str(i.name) ? `Start experiment ${quoted(i.name)}` : `Compare ${plural(count(i.variants), 'changed team')}`),
  test_fix: (i) => `Test a fix${atStep(i)}`,
  report_diagnosis: () => going('the diagnosis', 'Check'),
  app_look: () => going('the page', 'Look at'),
  app_open: (i) => going(pageNamed(i.path), 'Open'),
  app_act: (i) => `Use the page: ${plural(count(i.steps), 'step')}`,
  app_point: (i) => going(quoted(i.note), 'Show'),
  load_skill: (i) => going(str(i.name) ? `skill ${str(i.name).replace(/^\//, '')}` : 'a skill', 'Load'),
  kit_save: (i) => `Change ${kitPart(i)}`,
  kit_delete: (i) => `Delete ${kitPart(i)}`,
  runs_control: controlTitle,
  delegate: (i) => going(asked(i), 'Ask'),
  // Without `confirm` it only reads the repository's plan.
  project_import_git: (i) => (i.confirm === true ? 'Import from git' : going('a git repository', 'Check')),
  tools_find: (i) => going(`${str(i.server) ? `tools of ${str(i.server)}` : 'tools'}${str(i.query).trim() ? ` for ${quoted(i.query)}` : ''}`, 'Look up'),
  // It acts outside Shakedown: named by what it does, whatever came of it.
  tools_call: (i) => (str(i.tool) ? `Call ${str(i.tool)}${str(i.server) && ` on ${str(i.server)}`}` : 'Call a tool'),
};

/** Operations whose title can't be told (their name is missing), by what they may do. */
const BY_ACCESS = { edit: 'Make a change', spend: 'Start something that costs money', delete: 'Delete', app: 'Use the page', external: 'Send data out' } as const;

const VERBS = Object.keys(FORMS) as Verb[];

/** A tool or an operation by its name: its own words, else the operation's ("Change agent setup solo"). */
function titled(name: string, input: Input): Title {
  if (Object.hasOwn(TITLES, name)) return TITLES[name](input);
  const title = operationTitle({ name, args: input });
  const verb = operationReads(name) && VERBS.find((v) => title.startsWith(`${v} `));
  return verb ? [verb, title.slice(verb.length + 1)] : title;
}

function operation(t: ToolItem): Title {
  const called = calledOperation(t.input);
  if (called.name) return titled(called.name, called.args);
  const id = str(called.args.id);
  return [t.approval ? BY_ACCESS[t.approval.access] : 'Use an operation', id].filter(Boolean).join(' ');
}

/** Whether a change starts from nothing: what it changes doesn't exist yet. */
const isNew = (t: ToolItem) => /^@@ -0,0 /m.test(t.approval?.diff ?? '');

/** The call's title, never a function's name. */
export function toolTitle(t: ToolItem): string {
  const title = t.name === 'use_operation' ? operation(t) : titled(t.name, asRecord(t.input));
  if (typeof title !== 'string') return inState(title, t.state);
  // "the assistant's memory" is always there, if empty: it is never created.
  return isNew(t) ? title.replace(/^Change (?!the )/, 'Create ') : title;
}

const RUN_READS = ['runs_list', 'runs_overview', 'runs_steps', 'runs_find', 'runs_state', 'runs_compare', 'read_run'];
const ABOUT: Record<string, string> = {
  ...Object.fromEntries(RUN_READS.map((n) => [n, 'runs'])),
  experiments_results: 'results', docs_search: 'docs', docs_read: 'docs', find_operations: 'operations', app_look: 'the page', load_skill: 'skills',
  tools_find: 'tool servers',
};

/** What a call that only reads is about ("runs", "docs"); null for a call that may do more, or whose result matters on its own. */
export function readsAbout(t: ToolItem): string | null {
  if (t.name !== 'use_operation' && Object.hasOwn(ABOUT, t.name)) return ABOUT[t.name];
  const { name } = t.name === 'use_operation' ? calledOperation(t.input) : { name: isOperation(t.name) ? t.name : '' };
  return !t.approval && name && operationReads(name) ? 'the project' : null;
}

/** Tools that aren't operations but change the project, or may change anything outside it. */
const CHANGES = new Set(['test_fix', 'kit_save', 'kit_delete', 'tools_call']);

/** Whether a call may have changed or started something in the project: a core operation may, without asking first. */
export const mayChange = (t: ToolItem) =>
  !!t.approval || CHANGES.has(t.name) || ((t.name === 'use_operation' || isOperation(t.name)) && readsAbout(t) === null);

const list = (words: string[]) => (words.length < 2 ? words.join('') : `${words.slice(0, -1).join(', ')} and ${words.at(-1)}`);

/** "Read runs and docs · 5 calls, 1 failed". */
export function groupTitle(calls: ToolItem[]): string {
  const about = [...new Set(calls.map(readsAbout).filter((a) => a !== null))];
  const failed = calls.filter((c) => c.state === 'failed').length;
  return `Read ${list(about)} · ${plural(calls.length, 'call')}${failed ? `, ${failed} failed` : ''}`;
}
