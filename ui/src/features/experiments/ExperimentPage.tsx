import { CircleStop } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useParams, useSearchParams } from 'react-router-dom';
import { experiment as fetchExperiment, stopExperiment } from '@/api/experiments';
import { Button } from '@/components/ui/button';
import { Dialog, DialogActions, DialogContent } from '@/components/ui/dialog';
import { PageBody, PageGate, PageHeader, type Width } from '@/components/ui/page';
import { ErrorState } from '@/components/ui/state';
import { StatusMark } from '@/components/ui/status';
import { SetupsWhatMatters } from '@/features/review/WhatMatters';
import { useAction } from '@/hooks/useAction';
import { pollWhile, useQuery } from '@/hooks/useQuery';
import { useOnScreen } from '@/hooks/useOnScreen';
import { useTaskNames } from '@/hooks/useTasks';
import { experimentMark } from '@/lib/mark';
import { track } from '@/lib/productAnalytics';
import type { Experiment } from '@/model/experiment';
import ExperimentConfig from './ExperimentConfig';
import { measureRows } from './measureData';
import { columnOf } from './model';
import { Checks, Setups } from './Results';

/** While an experiment runs, it is read again this often. */
const POLL_MS = 2000;

/** The experiments named, read again while any of them runs. */
function useExperiments(ids: string[]) {
  const key = ids.join(',');
  const load = () => Promise.all(key.split(',').filter(Boolean).map(fetchExperiment));
  const { data, error, reload } = useQuery(key, load, pollWhile(POLL_MS, (v) => v.some((e) => e.status === 'running')));
  return { list: data, error, reload };
}

/** "Larchmont batch on hold · ▼ Usual courier loses capacity": the scenario in a line. */
function ScenarioLine({ e }: { e: Experiment }) {
  const names = e.tasks.map(useTaskNames());
  const disruptions = (e.setups[0]?.scenario?.disruptions ?? []).map((d) => d.label).filter(Boolean);
  return (
    <>
      <span className="max-w-3xl truncate" title={names.join(', ')}>{names.join(', ')}</span>
      {disruptions.map((d) => <span key={d}><span aria-hidden="true" className="text-warn">▼ </span>{d}</span>)}
    </>
  );
}

function StopButton({ id, onStopped }: { id: string; onStopped: () => void }) {
  const [open, setOpen] = useState(false);
  const { error, run } = useAction(async () => { await stopExperiment(id); onStopped(); });
  const stop = () => { setOpen(false); void run(); };
  return (
    <>
      <Button variant="ghost" onClick={() => setOpen(true)} title={error ?? undefined}><CircleStop />Stop</Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent title="Stop this experiment?" description="Ended runs stay scored.">
          <DialogActions onCancel={() => setOpen(false)} onGo={stop} danger label="Stop" />
        </DialogContent>
      </Dialog>
    </>
  );
}

/** As wide as the setups need: two side by side fit a narrow page, four a wide one. */
const widthFor = (n: number): Width => (n <= 2 ? 'narrow' : n === 3 ? 'default' : 'wide');

const ended = (e: Experiment) => e.setups.reduce((n, s) => n + s.summary.ended, 0);
const total = (e: Experiment) => e.setups.reduce((n, s) => n + s.summary.runs, 0);

function Header({ list, reload, width }: { list: Experiment[]; reload: () => void; width: Width }) {
  const one = list.length === 1 ? list[0] : null;
  const running = one?.status === 'running';
  return (
    <PageHeader width={width} title={one ? one.name : 'Comparison'}
      status={one && <StatusMark mark={experimentMark(one.status)} title={one.error ?? undefined} />}
      meta={<ScenarioLine e={list[0]} />}
      actions={running && one && <><span className="text-xs text-muted tabular-nums">{ended(one)} of {total(one)} runs</span><StopButton id={one.id} onStopped={reload} /></>} />
  );
}

function View({ ids }: { ids: string[] }) {
  const { list, error, reload } = useExperiments(ids);
  useOnScreen('Compares', ids.length > 1 && `experiments ${ids.join(', ')}`);
  if (!list) {
    return <PageGate width="default" title="Experiment" loadingTitle={<span className="block h-7 w-72 animate-pulse rounded-md bg-sunken" />} label="Loading the results…" rows={7} error={error} onRetry={reload} />;
  }
  const reports = list.flatMap((e) => e.setups);
  const width = widthFor(reports.length);
  return (
    <>
      <Header list={list} reload={reload} width={width} />
      <PageBody width={width}>
        {error && <ErrorState error={error} hint="Showing the last results read." onRetry={reload} />}
        {list.filter((e) => e.error && e.error !== 'stopped').map((e) => <ErrorState key={e.id} error={e.error!} hint="The experiment stopped early. The runs that ended are scored." />)}
        <Setups cols={reports.map(columnOf)} measures={measureRows(reports)} />
        {reports.length === 2 && list.every((e) => e.status !== 'running') && <SetupsWhatMatters reports={[reports[0], reports[1]]} />}
        <Checks reports={reports} />
        <ExperimentConfig list={list} />
      </PageBody>
    </>
  );
}

/** An experiment's results, one column per setup (`/experiments/:id`). */
export default function ExperimentPage() {
  const { id = '' } = useParams();
  return <View ids={[id]} />;
}

/** Several experiments' setups side by side (`/experiments/compare?ids=a,b`). */
export function ComparePage() {
  const [sp] = useSearchParams();
  useEffect(() => track('compare opened', { of: 'experiments' }), []);
  return <View ids={(sp.get('ids') ?? '').split(',').filter(Boolean)} />;
}
