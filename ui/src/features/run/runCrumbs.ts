// A run's breadcrumb under Experiments: its experiment, "Run 2", then "Fork" on a fork, then the
// view when it is not the run page ("World"). Each step but the last a link.
import { branchTree } from '@/features/runs/tree';
import { type Crumb, useCrumbs } from '@/features/shell/crumbs';
import { useQuery } from '@/hooks/useQuery';
import type { Branch } from '@/model/types';
import { type RunPlace, placeKey, placeOfRun, runNumber } from './experimentOf';

export interface RunCrumbsOf {
  place: RunPlace | null;
  runId: string;
  branchId: string;
  /** The run's branches. */
  siblings: Pick<Branch, 'id' | 'parent_id' | 'created_at'>[];
  /** The run's name outside an experiment (its task). */
  title: string;
  /** The view after the run's own crumbs, as on the world page. */
  view?: string;
}

/** The experiment's crumb: its file's page, else its own. */
function experimentCrumb(place: RunPlace | null): Crumb[] {
  const e = place?.run.experiment;
  return e ? [{ label: e.name, to: e.file ? `/experiments/file/${e.file}` : `/experiments/${e.id}` }] : [];
}

/** "Run 2" (its place in the experiment), else the run's name. */
function runLabel(place: RunPlace | null, runId: string, title: string): string {
  const n = place?.experiment ? runNumber(place.experiment, runId) : null;
  return n ? `Run ${n}` : title || 'Run';
}

export function runCrumbs({ place, runId, branchId, siblings, title, view }: RunCrumbsOf): Crumb[] {
  const depth = branchTree(siblings).find((x) => x.branch.id === branchId)?.depth ?? 0;
  const root = siblings.find((b) => !b.parent_id)?.id ?? branchId;
  const crumbs: Crumb[] = [...experimentCrumb(place), { label: runLabel(place, runId, title), to: `/runs/${runId}/${root}` }];
  if (depth > 0) crumbs.push({ label: depth > 1 ? `Fork ${depth}` : 'Fork', to: `/runs/${runId}/${branchId}` });
  if (view) crumbs.push({ label: view });
  return [...crumbs.slice(0, -1), { label: crumbs[crumbs.length - 1].label }];
}

/** The run's place (its experiment), read once per run and shared by the page's readers. */
export function useRunPlace(runId: string): RunPlace | null {
  return useQuery(runId ? placeKey(runId) : null, () => placeOfRun(runId), { shared: true }).data ?? null;
}

/** Names the run page's (or one of its views') breadcrumb. */
export function useRunCrumbs(of: Omit<RunCrumbsOf, 'place'>) {
  const place = useRunPlace(of.runId);
  useCrumbs(runCrumbs({ ...of, place }));
}
