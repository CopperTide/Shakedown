// The operations of the registry, in words: what each does to what, and which only read. The core
// ones are tools of their own; the rest are called through `use_operation`.
import { asRecord } from '@/lib/record';

const AREAS: Record<string, [one: string, many: string]> = {
  worlds: ['world', 'worlds'], scenarios: ['scenario', 'scenarios'], setups: ['agent setup', 'agent setups'],
  experiments: ['experiment', 'experiments'], runtimes: ['runtime', 'runtimes'], runs: ['run', 'runs'],
  project: ['project', 'project'], analytics: ['analytics', 'analytics'], explore: ['saved view', 'saved views'], questions: ['question', 'questions'],
};

/** Operations whose words don't follow from their name. `*` takes the id, when there is one. */
const NAMED: Record<string, string> = {
  project_status: 'Read the project’s status', project_update: 'Change the project settings', project_init: 'Create the project',
  project_import: 'Move earlier work into the project', project_import_git: 'Import from git', project_import_files: 'Import files',
  project_example: 'Add the example', project_restore: 'Undo a delete', project_export: 'Export the project', project_deleted: 'List what was deleted',
  worlds_rename_group: 'Rename a group of worlds', worlds_data: 'Read data of world *', worlds_data_put: 'Change data of world *', worlds_data_delete: 'Delete data of world *',
  setups_madl: 'Read the team graph of agent setup *', experiments_deploy: 'Run experiment *', experiments_runs: 'Read the runs of experiment *',
  runtimes_install: 'Install a runtime', runtimes_check: 'Check runtime *', runs_export: 'Export a run',
  analytics_search: 'Search the analytics', analytics_summary: 'Read the analytics',
  explore_query: 'Query the results', explore_sql: 'Query the results', explore_schema: 'Read what can be queried', explore_drill: 'Look into the results',
  questions_ask: 'Ask a model about a step', questions_list: 'Read the questions about a run',
};

const VERBS: Record<string, string> = {
  put: 'Change', delete: 'Delete', get: 'Read', save: 'Save', history: 'Read the history of', dependents: 'Check what uses',
};

/** The last words of operations that only read. Anything else may change something. */
const READS = new Set(['list', 'get', 'status', 'deleted', 'history', 'dependents', 'data', 'madl', 'runs', 'results', 'search', 'summary', 'query', 'sql', 'schema', 'drill']);

/** `setups.put` and `setups_put` → `['setups', 'put']`. */
function split(name: string): [area: string, verb: string] {
  const [area, ...verb] = name.replace('.', '_').split('_');
  return [area, verb.join('_')];
}

export interface Called { name: string; args: Record<string, unknown> }

/** The operation a `use_operation` call names (an empty name when it names none), and its arguments. */
export function calledOperation(input: unknown): Called {
  const { name, arguments: args } = asRecord(input);
  return typeof name === 'string' ? { name: name.replace('.', '_'), args: asRecord(args) } : { name: '', args: asRecord(input) };
}

export const operationReads = (name: string) => READS.has(split(name)[1]);

/** Whether a tool is an operation of the project's registry, as the core ones reach the page (`setups_put`). */
export const isOperation = (name: string) => Object.hasOwn(AREAS, split(name)[0]);

/** `some_tool-name` → "Some tool name". */
export function humanized(name: string): string {
  const words = name.replace(/[_.-]+/g, ' ').replace(/([a-z])([A-Z])/g, '$1 $2').toLowerCase().trim();
  return words ? words[0].toUpperCase() + words.slice(1) : 'Use a tool';
}

/** "Change agent setup solo", "List worlds". */
export function operationTitle({ name, args }: Called): string {
  const id = typeof args.id === 'string' ? args.id : '';
  // Own keys only: a tool named `constructor` is not one of these.
  if (Object.hasOwn(NAMED, name)) return NAMED[name].replace('*', id).trim();
  const [area, verb] = split(name);
  const words = Object.hasOwn(AREAS, area) ? AREAS[area] : null;
  if (words && verb === 'list') return `List ${words[1]}`;
  if (words && Object.hasOwn(VERBS, verb)) return `${VERBS[verb]} ${words[0]} ${id}`.trim();
  return humanized(name);
}
