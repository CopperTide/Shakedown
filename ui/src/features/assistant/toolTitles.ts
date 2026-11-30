// Each call in a few words. A call that only reads says what it does, then what it did ("Reading
// steps 12 to 20", "Read steps 12 to 20"); one that acts is named by its action, whatever came of it.
import { plural } from '@/lib/plural';
import { asRecord } from '@/lib/record';
import type { ToolItem } from '@/model/assistant';
import { calledOperation, humanized, operationReads, operationTitle } from './operations';
import { pageLabel } from './screen/pages';

type Input = Record<string, unknown>;
/** What it is doing and what it did; one text when both are the same. */
type Title = string | [doing: string, did: string];

const num = (v: unknown): number | null => (typeof v === 'number' ? v : typeof v === 'string' && /^\d+$/.test(v) ? Number(v) : null);
const str = (v: unknown) => (typeof v === 'string' ? v : '');
const count = (v: unknown) => (Array.isArray(v) ? v.length : 0);

const MAX_QUOTED = 60;
/** A few words in quotes. */
function quoted(v: unknown): string {
  const text = str(v).replace(/\s+/g, ' ').trim();
  return `“${text.length > MAX_QUOTED ? `${text.slice(0, MAX_QUOTED)}…` : text}”`;
}

const both = (rest: string, doing = 'Reading', did = 'Read'): Title => [`${doing} ${rest}`, `${did} ${rest}`];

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

const TITLES: Record<string, (i: Input) => Title> = {
  runs_list: (i) => both(`${[str(i.status), 'runs'].filter(Boolean).join(' ')}${str(i.task) && ` of task ${str(i.task)}`}`, 'Listing', 'Listed'),
  runs_overview: () => both('the overview of the run'),
  runs_steps: (i) => both(steps(i)),
  runs_find: (i) => both(`the run for ${quoted(i.query)}`, 'Searching', 'Searched'),
  runs_state: () => both('what a system held'),
  runs_compare: () => both('two runs', 'Comparing', 'Compared'),
  experiments_results: () => both('the results of the experiment'),
  docs_search: (i) => both(`the docs for ${quoted(i.query)}`, 'Searching', 'Searched'),
  docs_read: (i) => both(docLines(i)),
  read_run: () => both('the whole run'),
  wait_for_runs: (i) => both(`for ${waitedFor(i)}`, 'Waiting', 'Waited'),
  find_operations: (i) => both(`how to ${quoted(i.query)}`, 'Looking up', 'Looked up'),
  runs_start: () => 'Start a run',
  runs_fork: (i) => `Rerun${atStep(i)}`,
  experiments_start: (i) => (str(i.name) ? `Start experiment ${quoted(i.name)}` : `Compare ${plural(count(i.variants), 'changed team')}`),
  test_fix: (i) => `Test a fix${atStep(i)}`,
  report_diagnosis: () => both('the diagnosis', 'Checking', 'Checked'),
  app_look: () => both('the page', 'Looking at', 'Looked at'),
  app_open: (i) => both(pageNamed(i.path), 'Opening', 'Opened'),
  app_act: (i) => `Use the page: ${plural(count(i.steps), 'step')}`,
  app_point: (i) => both(quoted(i.note), 'Showing you', 'Showed you'),
};

/** Operations whose title can't be told (their name is missing), by what they may do. */
const BY_ACCESS = { edit: 'Make a change', spend: 'Start something that costs money', delete: 'Delete', app: 'Use the page' } as const;

function operation(t: ToolItem): Title {
  const called = calledOperation(t.input);
  if (called.name) return operationTitle(called);
  const id = str(called.args.id);
  return [t.approval ? BY_ACCESS[t.approval.access] : 'Use an operation', id].filter(Boolean).join(' ');
}

/** The call's title, never a function's name. */
export function toolTitle(t: ToolItem): string {
  const named = Object.hasOwn(TITLES, t.name) ? TITLES[t.name] : null;
  const title = t.name === 'use_operation' ? operation(t) : named ? named(asRecord(t.input)) : humanized(t.name);
  return typeof title === 'string' ? title : title[t.state === 'running' ? 0 : 1];
}

const RUN_READS = ['runs_list', 'runs_overview', 'runs_steps', 'runs_find', 'runs_state', 'runs_compare', 'read_run'];
const ABOUT: Record<string, string> = {
  ...Object.fromEntries(RUN_READS.map((n) => [n, 'runs'])),
  experiments_results: 'results', docs_search: 'docs', docs_read: 'docs', find_operations: 'operations', app_look: 'the page',
};

/** What a call that only reads is about ("runs", "docs"); null for a call that may do more, or whose result matters on its own. */
export function readsAbout(t: ToolItem): string | null {
  if (t.name !== 'use_operation') return Object.hasOwn(ABOUT, t.name) ? ABOUT[t.name] : null;
  const { name } = calledOperation(t.input);
  return !t.approval && name && operationReads(name) ? 'the project' : null;
}

/** Whether a call may have changed or started something in the project. */
export const mayChange = (t: ToolItem) =>
  !!t.approval || t.name === 'test_fix' || (t.name === 'use_operation' && readsAbout(t) === null);

const list = (words: string[]) => (words.length < 2 ? words.join('') : `${words.slice(0, -1).join(', ')} and ${words.at(-1)}`);

/** "Read runs and docs · 5 calls, 1 failed". */
export function groupTitle(calls: ToolItem[]): string {
  const about = [...new Set(calls.map(readsAbout).filter((a) => a !== null))];
  const failed = calls.filter((c) => c.state === 'failed').length;
  return `Read ${list(about)} · ${plural(calls.length, 'call')}${failed ? `, ${failed} failed` : ''}`;
}
