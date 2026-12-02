// One deployment of an experiment (`/experiments/:id`): its status and figures, Watch, Timeline and
// Compare, its runs' fork trees and its checks; and several experiments' setups side by side
// (`/experiments/compare?ids=a,b`). An id that names an experiment file opens the file's page.
import { ChevronLeft } from 'lucide-react';
import { useEffect } from 'react';
import { Link, Navigate, useParams, useSearchParams } from 'react-router-dom';
import { ApiError } from '@/api/client';
import { experiment as fetchExperiment } from '@/api/experiments';
import { getItem } from '@/api/project';
import { Button } from '@/components/ui/button';
import { PageBody, PageGate, PageHeader, type Width } from '@/components/ui/page';
import { EmptyState, ErrorState } from '@/components/ui/state';
import { SetupsWhatMatters } from '@/features/review/WhatMatters';
import { useCrumbs } from '@/features/shell/crumbs';
import { useOnScreen } from '@/hooks/useOnScreen';
import { pollWhile, useQuery } from '@/hooks/useQuery';
import { when } from '@/lib/format';
import { track } from '@/lib/productAnalytics';
import { goesOn } from '@/lib/status';
import type { Experiment } from '@/model/experiment';
import ExperimentConfig from './ExperimentConfig';
import { Folds } from './Fold';
import { measureRows } from './measureData';
import { columnOf } from './model';
import { Checks, Setups } from './Results';
import ResultView, { PassedChecks, compareIds, headerOf } from './ResultView';
import RetryRuns from './RetryRuns';
import StopButton from './StopButton';
import { summaryOf } from './summary';

/** While an experiment runs, it is read again this often. */
const POLL_MS = 2000;

const running = (e: Experiment) => goesOn(summaryOf(e).said.status);

/** The experiment, or null when there is none of that id. */
const fetchOrNull = (id: string) =>
  fetchExperiment(id).catch((e: unknown) => (e instanceof ApiError && e.status === 404 ? null : Promise.reject(e)));

/** The experiments named (null for one that doesn't exist), read again while any of them runs. */
function useExperiments(ids: string[]) {
  const key = ids.join(',');
  const load = () => Promise.all(key.split(',').filter(Boolean).map(fetchOrNull));
  const { data, error, reload } = useQuery(key, load, pollWhile(POLL_MS, (v) => v.some((e) => !!e && running(e))));
  return { list: data, error, reload };
}

/** As wide as the setups need: two side by side fit a narrow page, four a wide one. */
const widthFor = (n: number): Width => (n <= 2 ? 'narrow' : n === 3 ? 'default' : 'wide');

/** The trail under Experiments: the file it came from, then when it ran; else its name. */
const crumbsOf = (e: Experiment | undefined) => {
  if (!e) return [];
  return e.project_experiment
    ? [{ label: e.name, to: `/experiments/file/${e.project_experiment}` }, { label: when(e.created_at) }]
    : [{ label: e.name }];
};

function Deployment({ e, reload }: { e: Experiment; reload: () => void }) {
  return (
    <>
      <PageHeader width="default" title={e.name} meta={headerOf(e).meta}
        actions={e.status === 'running' ? <StopButton id={e.id} onStopped={reload} /> : <RetryRuns e={e} onRetried={reload} />} />
      <PageBody width="default" className="gap-6">
        <ResultView e={e} compare={compareIds(e)} />
        <Folds>
          <PassedChecks e={e} />
          <ExperimentConfig list={[e]} />
        </Folds>
      </PageBody>
    </>
  );
}

/** A missing experiment: the file of that id when there is one, else Not found with a way back. */
function Missing({ id }: { id: string }) {
  const file = useQuery(`experiment-file-exists:${id}`, () => getItem('experiments', id).then(() => true, () => false));
  if (file.data) return <Navigate to={`/experiments/file/${id}`} replace />;
  if (file.data == null) return null;
  return <PageBody><EmptyState title="Not found" action={<Button asChild><Link to="/experiments"><ChevronLeft />Experiments</Link></Button>} /></PageBody>;
}

/** One experiment's results (`/experiments/:id`). */
export default function ExperimentPage() {
  const { id = '' } = useParams();
  const { list, error, reload } = useExperiments([id]);
  useCrumbs(crumbsOf(list?.[0] ?? undefined));
  if (list?.[0] === null) return <Missing id={id} />;
  if (!list?.[0]) return <PageGate width="default" title="Experiment" loadingTitle={<span className="block h-7 w-72 animate-pulse rounded-md bg-sunken" />} label="Loading" rows={7} error={error} onRetry={reload} />;
  return <Deployment e={list[0]} reload={reload} />;
}

/** Several experiments' setups side by side (`/experiments/compare?ids=a,b`). */
export function ComparePage() {
  const [sp] = useSearchParams();
  const ids = (sp.get('ids') ?? '').split(',').filter(Boolean);
  useEffect(() => track('compare opened', { of: 'experiments' }), []);
  useCrumbs([{ label: 'Compare' }]);
  const { list, error, reload } = useExperiments(ids);
  useOnScreen('Compares', ids.length > 1 && `experiments ${ids.join(', ')}`);
  if (!list) return <PageGate width="default" title="Compare" label="Loading" rows={7} error={error} onRetry={reload} />;
  const found = list.filter((e): e is Experiment => !!e);
  const reports = found.flatMap((e) => e.setups);
  const width = widthFor(reports.length);
  return (
    <>
      <PageHeader width={width} title="Compare" />
      <PageBody width={width}>
        {error && <ErrorState error={error} onRetry={reload} />}
        <Setups cols={reports.map(columnOf)} measures={measureRows(reports)} />
        {reports.length === 2 && found.every((e) => !running(e)) && <SetupsWhatMatters reports={[reports[0], reports[1]]} />}
        <Checks reports={reports} />
        <Folds><ExperimentConfig list={found} /></Folds>
      </PageBody>
    </>
  );
}
