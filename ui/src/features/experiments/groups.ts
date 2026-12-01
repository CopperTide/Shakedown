// The experiments list's rows: one per experiment file, its deployments folded under the newest
// ("3 earlier"), and one per name for experiments with no file (made before the project, or whose
// file was deleted). A deployment without a file folds under the file of the same name. Pure.
import type { ListedExperiment } from '@/model/experiment';
import type { ItemSummary } from '@/model/project';

export interface Group {
  /** The file's id, or `name:` and the name for experiments with no file. */
  key: string;
  label: string;
  /** Where the row goes: the file's page, else the newest deployment's. */
  href: string;
  file: ItemSummary | null;
  /** The newest deployment; null for a file never deployed. */
  latest: ListedExperiment | null;
  /** The older deployments, newest first. */
  earlier: ListedExperiment[];
}

const norm = (s: string) => s.trim().toLowerCase();
const newestFirst = (a: ListedExperiment, b: ListedExperiment) => b.created_at.localeCompare(a.created_at);

/** The groups, the most recently deployed first and files never deployed last. */
export function groupsOf(files: ItemSummary[], listed: ListedExperiment[]): Group[] {
  const byId = new Map(files.map((f) => [f.id, f]));
  const byLabel = new Map(files.map((f) => [norm(f.label), f]));
  const of = new Map<string, ListedExperiment[]>();
  for (const e of listed) {
    const file = (e.project_experiment && byId.get(e.project_experiment)) || byLabel.get(norm(e.name));
    const key = file ? file.id : `name:${norm(e.name)}`;
    of.set(key, [...(of.get(key) ?? []), e]);
  }
  const group = (key: string, file: ItemSummary | null): Group => {
    const [latest = null, ...earlier] = [...(of.get(key) ?? [])].sort(newestFirst);
    const href = file ? `/experiments/file/${file.id}` : `/experiments/${latest?.id}`;
    return { key, label: file?.label ?? latest?.name ?? key, href, file, latest, earlier };
  };
  const groups = [
    ...files.map((f) => group(f.id, f)),
    ...[...of.keys()].filter((k) => k.startsWith('name:')).map((k) => group(k, null)),
  ];
  const at = (g: Group) => g.latest?.created_at ?? '';
  return groups.sort((a, b) => at(b).localeCompare(at(a)) || a.label.localeCompare(b.label));
}

/** The groups whose label contains `query` (any case). */
export const searched = (groups: Group[], query: string) =>
  groups.filter((g) => !query.trim() || norm(g.label).includes(norm(query)) || norm(g.file?.scenario ?? '').includes(norm(query)));
