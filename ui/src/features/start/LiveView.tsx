import { ListTree, Pause, Play, CircleStop } from 'lucide-react';
import { type ReactNode, useMemo, useState } from 'react';
import { Link } from 'react-router-dom';
import { setPaused, stopBranch } from '@/api/branches';
import { Button } from '@/components/ui/button';
import { Dialog, DialogActions, DialogContent } from '@/components/ui/dialog';
import { Hint } from '@/components/ui/hint';
import { Panel } from '@/components/ui/panel';
import { SidePanel } from '@/components/ui/side-panel';
import { EmptyState, ErrorState } from '@/components/ui/state';
import { StatusMark } from '@/components/ui/status';
import { RunReview } from '@/features/review/RunReview';
import ActionTimeline from '@/features/run/ActionTimeline';
import { type Flow, clockText, flowMark, flowOf, isLive, pausesOf } from '@/features/run/flow';
import Inspector from '@/features/run/Inspector';
import { type Result, resultOf } from '@/features/run/result';
import RunMenu from '@/features/run/RunMenu';
import { RunErrorBanner } from '@/features/run/RunShell';
import { taskOf } from '@/features/run/runStats';
import StepStepper from '@/features/run/StepStepper';
import { stepSummary } from '@/features/run/stepSummary';
import { summarize } from '@/features/run/timeline';
import { useBranch } from '@/features/run/useBranch';
import { useStepKeys } from '@/features/run/useStepKeys';
import { useStepParam, withStep } from '@/features/run/useStepParam';
import { type Timeline, useTimeline } from '@/features/run/useTimeline';
import TwinView, { useWorldView } from '@/features/world/TwinView';
import { useViews } from '@/features/world/useWorld';
import { useAction } from '@/hooks/useAction';
import { useNow } from '@/hooks/useNow';
import { useOnScreen } from '@/hooks/useOnScreen';
import { cn } from '@/lib/cn';
import type { BranchDetail, Event } from '@/model/types';

type Main = 'timeline' | 'twin';

/** Timeline or Digital Twin: two quiet words, the one on screen in the foreground. */
function MainSwitch({ main, setMain }: { main: Main; setMain: (m: Main) => void }) {
  const cls = (on: boolean) => cn('px-1 py-1 text-sm', on ? 'font-medium text-fg' : 'text-muted hover:text-fg');
  return (
    <div className="ml-auto flex gap-3" role="group" aria-label="What to show">
      <button type="button" className={cls(main === 'timeline')} aria-pressed={main === 'timeline'} onClick={() => setMain('timeline')}>Timeline</button>
      <button type="button" className={cls(main === 'twin')} aria-pressed={main === 'twin'} onClick={() => setMain('twin')}>Digital Twin</button>
    </div>
  );
}

/**
 * Pause or Resume, Stop, the status and the time so far (the task and team are its tooltip), and
 * the Timeline | Digital Twin switch; once the run has ended, its result takes the status's place.
 */
function Toolbar({ flow, place, seconds, title, main, setMain, onPause, onStop, busy, result }: {
  flow: Flow; place?: number | null; seconds: number | null; title: string; main: Main; setMain: (m: Main) => void;
  onPause: (paused: boolean) => void; onStop: () => void; busy: boolean; result?: ReactNode;
}) {
  const live = isLive(flow);
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
      {live && (flow === 'paused'
        ? <Button variant="primary" onClick={() => onPause(false)} disabled={busy}><Play />Resume</Button>
        : <Button onClick={() => onPause(true)} disabled={busy || flow === 'starting' || flow === 'queued'}><Pause />Pause</Button>)}
      {live && <Button variant="ghost" onClick={onStop} disabled={busy || flow === 'starting'}><CircleStop />Stop</Button>}
      {result ?? <StatusMark mark={flowMark(flow, place)} className="text-sm" title={title} />}
      {seconds != null && <span className="font-mono text-sm text-muted" title={title}>{clockText(seconds)}</span>}
      <MainSwitch main={main} setMain={setMain} />
    </div>
  );
}

/** Passed or Failed (or Stopped, Error) and one plain sentence on why; Details, and the rest under ⋯. */
function ResultLine({ r, details, menu }: { r: Result; details: string; menu: ReactNode }) {
  const m = flowMark(r.flow);
  // A failure says why on the screen; any other ending says it on hovering its word.
  const failed = r.flow === 'failed' || r.flow === 'error';
  return (
    <div role="status" className="flex min-w-0 flex-1 flex-wrap items-center gap-x-3 gap-y-2">
      <span className={cn('flex items-center gap-1.5 text-base font-semibold', m.abnormal && 'text-alarm')}><span aria-hidden="true" className="font-mono">{m.glyph}</span><Hint hint={failed ? undefined : r.why}>{r.title}</Hint></span>
      {failed && <span className="min-w-0 text-sm">{r.why}</span>}
      <span className="flex gap-1.5">
        <Button asChild title="Everything about this run: event log, trace, figures"><Link to={details}><ListTree />Details</Link></Button>
        {menu}
      </span>
    </div>
  );
}

/** The step in a sentence or two; the raw record behind Details. */
function StepDrawer({ d, event, onClose, nav }: { d: BranchDetail; event: Event; onClose: () => void; nav: ReactNode }) {
  const s = stepSummary(event, d.events, d.team);
  return (
    <SidePanel title={s.title} meta={nav} onClose={onClose} className="w-full rounded-lg border @min-[720px]:w-[360px] @min-[720px]:shrink-0">
      <p className={cn('px-3 py-3 text-sm leading-6', s.abnormal && 'font-medium text-alarm')}>{s.text}</p>
      <details className="border-t border-line">
        <summary className="cursor-pointer px-3 py-2 text-xs font-medium text-muted hover:text-fg">Details</summary>
        <Inspector branchId={d.id} event={event} team={d.team} events={d.events} />
      </details>
    </SidePanel>
  );
}

/** The world being restored: calm words, not a blank screen. */
function Restoring({ line }: { line: string }) {
  return (
    <div className="flex flex-col items-center gap-3 px-6 py-24 text-center" title="Every system starts from the same saved state, so each step can be replayed later. This takes a minute or so.">
      <span className="relative block h-1 w-48 overflow-hidden rounded-full bg-sunken"><span className="absolute inset-y-0 w-1/3 animate-slide rounded-full bg-line-strong" /></span>
      <p className="text-base font-medium">{line}</p>
    </div>
  );
}

const NO_STEPS: number[] = [];

type SetStep = (next: number | null | ((s: number | null) => number | null)) => void;

function TimelineMain({ d, now, selected, onSelect, timeline: { lanes, span }, models, setModels }: {
  d: BranchDetail; now: number; selected: number | null; onSelect: SetStep; timeline: Timeline; models: boolean; setModels: (m: boolean) => void;
}) {
  const live = d.status === 'running';
  const pauses = useMemo(() => pausesOf(d.events, now), [d.events, now]);
  return (
    <Panel>
      {span ? <ActionTimeline lanes={lanes} team={d.team} span={span} selected={selected} onSelect={onSelect} models={models} onModels={setModels} live={live} pauses={pauses} />
        : <EmptyState title="The world is ready" />}
    </Panel>
  );
}

function TwinMain({ d, scrub }: { d: BranchDetail; scrub: boolean }) {
  const { views, error } = useViews(d.id, d);
  const w = useWorldView(d, views);
  if (!views.length) return <Panel><EmptyState title="No world view yet" hint={error ? `Couldn't load it: ${error}` : undefined} /></Panel>;
  return <TwinView w={w} views={views} scrub={scrub} />;
}

/** Pause, Resume and Stop: one request at a time, its failure said in words. */
function useControls(branchId: string, reload: () => void) {
  const [stopping, setStopping] = useState(false);
  const { busy, error, run } = useAction(async (f: () => Promise<unknown>) => { await f(); reload(); });
  const act = (f: () => Promise<unknown>) => { void run(f); };
  return { busy, error, stopping, setStopping, pause: (p: boolean) => act(() => setPaused(branchId, p)), stop: () => { setStopping(false); act(() => stopBranch(branchId)); } };
}

/** The timeline (with the step drawer beside it) or the twin. */
function MainArea({ d, main, flow, now, selected, onSelect }: {
  d: BranchDetail; main: Main; flow: Flow; now: number; selected: number | null; onSelect: SetStep;
}) {
  const [models, setModels] = useState(true);
  const timeline = useTimeline(d, models);
  const event = main === 'timeline' ? d.events.find((e) => e.seq === selected) : undefined;
  useStepKeys(main === 'timeline' ? timeline.order : NO_STEPS, timeline.lanes, onSelect);
  return (
    <div className="@container"><div className="flex flex-col gap-3 @min-[720px]:flex-row @min-[720px]:items-start">
      <div className="min-w-0 flex-1">
        {main === 'timeline' ? <TimelineMain d={d} now={now} selected={selected} onSelect={onSelect} timeline={timeline} models={models} setModels={setModels} /> : <TwinMain d={d} scrub={!isLive(flow) || flow === 'paused'} />}
      </div>
      {event && <StepDrawer d={d} event={event} onClose={() => onSelect(null)} nav={<StepStepper order={timeline.order} lanes={timeline.lanes} selected={selected} onSelect={onSelect} />} />}
    </div></div>
  );
}

/** The result line of an ended run, or null while it runs. */
function endedLine(d: BranchDetail, runId: string, selected: number | null): ReactNode {
  const r = resultOf(d);
  if (!r) return null;
  return <ResultLine r={r} details={withStep(`/runs/${runId}/${d.id}`, selected)} menu={<RunMenu runId={runId} d={d} page="live" step={selected} />} />;
}

/** A run, live: the toolbar, the timeline or the twin filling in as steps happen, the step drawer, and the result when it ends. */
export function LiveRun({ runId, branchId, nameOf }: { runId: string; branchId: string; nameOf: (taskId: string) => string }) {
  const { detail: d, error, reload } = useBranch(branchId, runId);
  const [main, setMain] = useState<Main>('timeline');
  useOnScreen('View', main === 'timeline' ? 'Timeline' : 'Digital Twin');
  const [selected, setSelected] = useStepParam();
  const c = useControls(branchId, reload);
  const flow = flowOf(d);
  const now = useNow(isLive(flow));
  const title = d ? `${nameOf(taskOf(d.events))} · ${d.team.name}` : '';
  return (
    <div className="flex flex-col gap-3">
      <Toolbar flow={flow} place={d?.queue_position} seconds={d ? summarize(d, d.events, now).seconds : null} title={title} main={main} setMain={setMain} busy={c.busy}
        onPause={c.pause} onStop={() => c.setStopping(true)} result={d ? endedLine(d, runId, selected) : null} />
      <RunErrorBanner error={error} onRetry={reload} />
      {c.error && <ErrorState error={c.error} hint="The run carries on as it was." />}
      {d && <RunReview d={d} onStep={setSelected} />}
      {d && <MainArea d={d} main={main} flow={flow} now={now} selected={selected} onSelect={setSelected} />}
      <Dialog open={c.stopping} onOpenChange={c.setStopping}>
        <DialogContent title="Stop this run?" description="It ends unscored; its steps stay recorded.">
          <DialogActions onCancel={() => c.setStopping(false)} onGo={c.stop} danger label="Stop the run" />
        </DialogContent>
      </Dialog>
    </div>
  );
}

/** Before the run exists: the toolbar says Starting, and the world being restored. */
export function StartingRun({ title, line }: { title: string; line: string }) {
  return (
    <div className="flex flex-col gap-3">
      <Toolbar flow="starting" seconds={null} title={title} main="timeline" setMain={() => {}} onPause={() => {}} onStop={() => {}} busy />
      <Restoring line={line} />
    </div>
  );
}
