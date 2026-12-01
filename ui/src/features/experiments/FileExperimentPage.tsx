// An experiment file (`/experiments/file/:id`): its newest deployment's status and figures,
// Watch, Timeline and Compare, the runs' fork trees and the checks; the earlier deployments folded;
// any problems in its file first and its configuration folded last. Deploy experiment and a ⋯ menu
// holding Delete in the header.
import { ChevronLeft } from 'lucide-react';
import { useState } from 'react';
import { Link, useNavigate, useParams } from 'react-router-dom';
import { ApiError } from '@/api/client';
import { experimentRuns, getItem } from '@/api/project';
import { Button } from '@/components/ui/button';
import { Hint } from '@/components/ui/hint';
import { PageBody, PageHeader } from '@/components/ui/page';
import { EmptyState, ErrorState, LoadingState } from '@/components/ui/state';
import { useCrumbs } from '@/features/shell/crumbs';
import { useProjectChanged } from '@/hooks/useProjectItems';
import { pollWhile, useQuery } from '@/hooks/useQuery';
import { goesOn } from '@/lib/status';
import type { Experiment } from '@/model/experiment';
import type { ExperimentBody, Item, ItemKind } from '@/model/project';
import DeployDialog from './DeployDialog';
import Earlier from './Earlier';
import ExperimentMenu from './ExperimentMenu';
import FileConfig, { FileProblems } from './FileConfig';
import { Folds } from './Fold';
import ResultView, { PassedChecks, compareIds, headerOf } from './ResultView';
import StopButton from './StopButton';
import { summaryOf } from './summary';

/** The experiment and the labels of everything it names; null when there is no such experiment. */
async function load(id: string) {
  const item = await getItem<ExperimentBody>('experiments', id).catch((e: unknown) => {
    if (e instanceof ApiError && e.status === 404) return null;
    throw e;
  });
  if (!item) return null;
  const named: [ItemKind, string][] = [['scenarios', item.body.scenario], ['worlds', item.body.world],
    ...item.body.setups.map((s): [ItemKind, string] => ['setups', s]),
    ...(item.body.parent ? [['experiments', item.body.parent] as [ItemKind, string]] : [])];
  const labels: Record<string, string> = {};
  await Promise.all(named.map(async ([kind, name]) => {
    labels[name] = await getItem(kind, name).then((i) => i.label, () => name);
  }));
  return { item, labels };
}

const POLL_MS = 3000;
const live = (d: { deployments: Experiment[] }) => d.deployments.some((e) => goesOn(summaryOf(e).said.status));

function NotFound() {
  return (
    <PageBody width="default">
      <EmptyState title="Not found" action={<Button asChild><Link to="/experiments"><ChevronLeft />Experiments</Link></Button>} />
    </PageBody>
  );
}

/** Stop while the newest runs, Deploy experiment, and the ⋯ menu holding Delete. */
function Actions({ id, label, latest, onStopped, onDeployed, body }: {
  id: string; label: string; latest: Experiment | undefined; onStopped: () => void; onDeployed: () => void; body: ExperimentBody;
}) {
  const navigate = useNavigate();
  return (
    <>
      {latest?.status === 'running' && <StopButton id={latest.id} onStopped={onStopped} />}
      <ExperimentMenu id={id} label={label} onDeleted={() => navigate('/experiments')} />
      <DeployDialog id={id} body={body} onDeployed={onDeployed} />
    </>
  );
}

/** "World › Scenario": where the experiment sits, on hovering its title. */
const whereOf = (body: ExperimentBody, labels: Record<string, string>) =>
  [body.world, body.scenario].map((x) => labels[x] ?? x).join(' › ');

/** The page once the file is read: the newest deployment's results, the earlier ones, the configuration. */
function Loaded({ id, item, labels, reload }: { id: string; item: Item<ExperimentBody>; labels: Record<string, string>; reload: () => void }) {
  const [version, setVersion] = useState(0);
  const runs = useQuery(`experiment-runs:${id}:${version}`, () => experimentRuns(id), pollWhile(POLL_MS, live));
  useProjectChanged(runs.reload);
  const [latest, ...earlier] = runs.data?.deployments ?? [];
  return (
    <>
      <PageHeader width="default" title={<Hint hint={whereOf(item.body, labels)}>{item.label}</Hint>} meta={latest && headerOf(latest).meta}
        actions={<Actions id={id} label={item.label} latest={latest} body={item.body} onStopped={runs.reload} onDeployed={() => setVersion((v) => v + 1)} />} />
      <PageBody width="default" className="gap-6">
        <FileProblems problems={item.problems} />
        {runs.error && <ErrorState error={runs.error} onRetry={runs.reload} />}
        {latest ? <ResultView e={latest} compare={compareIds(latest, earlier[0]?.id)} /> : runs.data && <EmptyState title="Not run yet" />}
        <Folds>
          {latest && <PassedChecks e={latest} />}
          <Earlier list={earlier} />
          <FileConfig id={id} body={item.body} revision={item.revision} labels={labels} onSaved={reload} />
        </Folds>
      </PageBody>
    </>
  );
}

export default function FileExperimentPage() {
  const { id = '' } = useParams();
  const q = useQuery(`experiment-file:${id}`, () => load(id));
  useCrumbs(q.data ? [{ label: q.data.item.label }] : []);
  useProjectChanged(q.reload);
  if (q.error) return <PageBody><ErrorState error={q.error} onRetry={q.reload} /></PageBody>;
  if (q.data === null && !q.loading) return <NotFound />;
  if (!q.data) return <PageBody><LoadingState label="Loading" /></PageBody>;
  return <Loaded id={id} item={q.data.item} labels={q.data.labels} reload={q.reload} />;
}
