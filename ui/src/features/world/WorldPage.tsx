import { useParams } from 'react-router-dom';
import { StatusChip } from '@/components/marks';
import { PageBody, PageGate, PageHeader } from '@/components/ui/page';
import { Panel } from '@/components/ui/panel';
import { EmptyState } from '@/components/ui/state';
import RunMenu from '@/features/run/RunMenu';
import { taskOf } from '@/features/run/runStats';
import { useRunCrumbs } from '@/features/run/runCrumbs';
import { useBranch } from '@/features/run/useBranch';
import { recordedLine } from '@/features/scenario/scenario';
import { runStartOf } from '@/model/events';
import type { BranchView } from '@/model/twin';
import type { BranchDetail } from '@/model/types';
import { useWorldViews } from '@/features/views/useViews';
import ViewsWorld from '@/features/views/ViewsWorld';
import { drivenLine } from './page';
import TwinView, { useWorldView } from './TwinView';
import { useViews } from './useWorld';

/** The twin's title and the run's status; the task, the disruption and the rest are its tooltip, the run's other views under ⋯. */
function Header({ runId, d, title, step }: { runId: string; d: BranchDetail; title: string; step: number | null }) {
  const driven = drivenLine(d.events);
  const scenario = recordedLine(runStartOf(d.events)?.scenario);
  const tip = [`Digital twin · task ${taskOf(d.events)}`, driven, d.fork_note, scenario && `▼ ${scenario}`].filter(Boolean).join('\n');
  return <PageHeader title={<span title={tip}>{title}</span>} status={<StatusChip of={d} />} actions={<RunMenu runId={runId} d={d} page="world" step={step} />} />;
}

function Body({ runId, d, views }: { runId: string; d: BranchDetail; views: BranchView[] }) {
  const w = useWorldView(d, views);
  if (!w.s.view) return null;
  return (
    <>
      <Header runId={runId} d={d} title={w.s.view.title} step={w.s.current} />
      <PageBody className="gap-2.5"><TwinView w={w} views={views} /></PageBody>
    </>
  );
}

/** The digital twin of the run's world: the twin's views, or the run's empty state. */
function TwinWorld({ runId, branchId, detail }: { runId: string; branchId: string; detail: BranchDetail }) {
  const { views, error: viewError } = useViews(branchId, detail);
  if (!views.length) {
    return (
      <><PageHeader title="World" status={<StatusChip of={detail} />} actions={<RunMenu runId={runId} d={detail} page="world" step={null} />} />
        <PageBody><Panel>
          <EmptyState title="No world view" hint={viewError ? `Couldn't load the views: ${viewError}` : undefined} />
        </Panel></PageBody></>
    );
  }
  return <Body runId={runId} d={detail} views={views} />;
}

/**
 * The run's world at any step: the screens its world's view files declare (`features/views`), else the
 * benchmark's digital twin (an HMI overview and a scrubber); the twin too when the world views can't be read.
 */
export default function World() {
  const { runId = '', branchId = '' } = useParams();
  const { detail, siblings, error, reload } = useBranch(branchId, runId, { lean: true });
  const worldViews = useWorldViews(branchId);
  useRunCrumbs({ runId, branchId, siblings, title: 'Run', view: 'World' });
  if (!detail || !worldViews.settled) return <PageGate title="World" label="Loading the world…" rows={6} error={error} onRetry={reload} />;
  if (worldViews.defs?.views?.length) return <ViewsWorld runId={runId} d={detail} defs={worldViews.defs} />;
  return <TwinWorld runId={runId} branchId={branchId} detail={detail} />;
}
