import type { LaneRow } from '@/model/lanes';
import { memo, useCallback, useEffect, useMemo, useState } from 'react';
import { useLocation, useNavigate, useParams, useSearchParams } from 'react-router-dom';
import { ApproximateMark, StatusChip } from '@/components/marks';
import { PageBody, PageGate, PageHeader, Stat } from '@/components/ui/page';
import { Panel, PanelHeader } from '@/components/ui/panel';
import { Split } from '@/components/ui/split';
import { Hint } from '@/components/ui/hint';
import { MarkIcon } from '@/components/ui/mark-icon';
import { Notice } from '@/components/ui/state';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import Coordination from './derived/Coordination';
import NeedsAHuman from './derived/NeedsAHuman';
import { RunReview } from '@/features/review/RunReview';
import { recordedLine } from '@/features/scenario/scenario';
import { drivenLine } from '@/features/world/page';
import { useOnScreen } from '@/hooks/useOnScreen';
import { useTaskNames } from '@/hooks/useTasks';
import { duration } from '@/lib/format';
import { runStartOf } from '@/model/events';
import { costIsUnknown, teamProviders } from '@/model/providers';
import { worldLine } from '@/model/restore';
import type { Branch, BranchDetail, Event } from '@/model/types';
import ActionTimeline from './ActionTimeline';
import AgentInspector from './agent/AgentInspector';
import AskStep from './AskStep';
import { type ForkChoice, forkChoiceOf } from './architecture';
import BestSoFar from './BestSoFar';
import { studyOf } from './candidates';
import EventLog from './EventLog';
import { logRows } from './logFilter';
import { LogFilters, useLogFilter } from './LogFilters';
import { forkShiftMs, onForkClock } from '@/model/forkTime';
import { pausesOf } from './flow';
import { forkNotice } from './forkNotice';
import ForkPanel from './ForkPanel';
import Inspector from './Inspector';
import { capLine } from './budget';
import MetricsPanel from './Metrics';
import RunMenu from './RunMenu';
import { useRunCrumbs } from './runCrumbs';
import RunSwitcher from './RunSwitcher';
import { RunErrorBanner, StepSidePanel, useExpanded } from './RunShell';
import StepStepper from './StepStepper';
import { checksText, runStats, safetyLine, taskOf } from './runStats';
import { formatCost, summarize } from './timeline';
import { useBranch } from './useBranch';
import { useStepKeys } from './useStepKeys';
import { useStepParam } from './useStepParam';
import { type Timeline, useTimeline } from './useTimeline';
import Waterfall, { TRACE_HINT } from './Waterfall';

/** How the run's agents ran, from its `run_start` (old runs: a chain with a handoff required). */
export function runnerLine(events: Event[]): string {
  const rs = runStartOf(events);
  if (!rs) return '';
  if (!rs.runner) return 'Agents ran one after another, each handing off to the next (recorded before runners).';
  return {
    chain: 'Agents ran one after another; handoffs and messages optional.',
    concurrent: 'Agents ran at once; handoffs and messages optional.',
    dispatch: 'A lead dispatched work to the team; agents woke for work, reported back and stayed available.',
    external: 'An external system drove the agents through their endpoints.',
  }[rs.runner];
}

/** The figures that say how it went: time, cost, the check, safety and any refusal. */
const Stats = memo(function Stats({ detail }: { detail: BranchDetail }) {
  const sm = summarize(detail, detail.events);
  const st = runStats(detail.events, detail.start_seq);
  const cost = formatCost(sm.cost_usd, sm.cost_source, teamProviders(detail.team).some(costIsUnknown));
  const cap = capLine(detail.budget, sm.cost_usd);
  return (
    <div className="grid grid-cols-3 gap-x-8 gap-y-2 pt-2 sm:flex sm:flex-wrap sm:items-end">
      <Stat label={sm.live ? 'Time so far' : 'Time'} value={duration(sm.seconds)} />
      <Stat label="Cost" value={cost.replace(/ \(.*\)$/, '')} title={cost} />
      {cap && <Stat label="Spend cap" value={cap} abnormal={detail.status === 'budget_exceeded'} title={sm.scope ? `Counted ${sm.scope}` : undefined} />}
      {st.check && <Stat label="Checks" title="Checks passed" value={checksText(st.check)} />}
      {st.safety && <Stat label="Safety" value={safetyLine(st.safety)} abnormal={st.safety.violated > 0} />}
      {st.abnormal > 0 && <Stat label="Refused" title="Actions refused or failed" value={<span className="inline-flex items-center gap-1"><MarkIcon glyph="⚠" className="size-3.5" />{st.abnormal}</span>} abnormal />}
    </div>
  );
});

/** The rest, folded: the world, how the agents ran, the disruption, tokens, steps, and the deployment estimate. */
const More = memo(function More({ detail }: { detail: BranchDetail }) {
  const sm = summarize(detail, detail.events);
  const st = runStats(detail.events, detail.start_seq);
  const scenario = recordedLine(runStartOf(detail.events)?.scenario);
  const lines = [detail.fork_note, worldLine(detail.events), runnerLine(detail.events), drivenLine(detail.events), scenario && `▼ ${scenario}`, sm.scope].filter(Boolean);
  return (
    <details className="group border-t border-line">
      <summary className="cursor-pointer py-3 text-sm text-muted hover:text-fg">More</summary>
      <div className="flex flex-col gap-3 pb-4">
        <ul className="flex flex-col gap-1 text-xs text-muted">{lines.map((l) => <li key={l as string}>{l}</li>)}</ul>
        <div className="flex flex-wrap gap-x-8 gap-y-2">
          <Stat label="Tokens" value={(detail.metrics?.tokens ?? sm.tokens).toLocaleString()} />
          <Stat label="Steps" value={st.steps} />
          <Stat label="Reads · writes" value={`${st.reads} · ${st.writes}`} />
          <Stat label="Branch" value={detail.id.slice(0, 8)} />
        </div>
        {detail.metrics && <><h3 className="text-label font-semibold">Deployment estimate</h3><MetricsPanel m={detail.metrics} /></>}
      </div>
    </details>
  );
});

function Header({ runId, detail, siblings, title, step }: { runId: string; detail: BranchDetail; siblings: Branch[]; title: string; step: number | null }) {
  return (
    <PageHeader title={title}
      status={<><StatusChip of={detail} /><ApproximateMark of={detail} /></>}
      actions={<RunMenu runId={runId} d={detail} page="details" step={step} siblings={siblings} />}>
      <Stats detail={detail} />
    </PageHeader>
  );
}

function Side({ runId, detail, event, forking, setForking, autoRows, choice, onSelect, order, lanes, expanded, onExpand }: {
  runId: string; detail: BranchDetail; event: Event | null; forking: boolean; setForking: (f: boolean) => void; autoRows: boolean; choice: ForkChoice; onSelect: (s: number) => void;
  order: number[]; lanes: LaneRow[]; expanded: boolean; onExpand: (on: boolean) => void;
}) {
  const nav = useNavigate();
  return (
    <StepSidePanel nav={<StepStepper order={order} lanes={lanes} selected={event?.seq ?? null} onSelect={onSelect} />} expanded={expanded} onExpand={onExpand}>
      {forking && event && (
        <div className="border-b border-line bg-raised">
          <ForkPanel key={`${detail.id}:${event.seq}`} branch={detail} seq={event.seq} choice={choice} onClose={() => setForking(false)}
            onForked={(r) => nav(`/runs/${runId}/${r.branch_id}`, { state: { notice: forkNotice(r) } })} />
        </div>
      )}
      <Inspector branchId={detail.id} event={event} team={detail.team} autoRows={autoRows} events={detail.events} />
      {event && <AskStep key={`${detail.id}:${event.seq}`} branchId={detail.id} seq={event.seq} onStep={onSelect} />}
    </StepSidePanel>
  );
}

const TABS = { timeline: 'Timeline', log: 'Event log', coordination: 'Coordination', agent: 'Agent' } as const;

function Main({ detail, timeline: { lanes, span }, selected, onSelect, models, setModels }: {
  detail: BranchDetail; timeline: Timeline; selected: number | null; onSelect: (s: number | null) => void; models: boolean; setModels: (m: boolean) => void;
}) {
  const live = detail.status === 'running';
  const [tab, setTab] = useState<string>('timeline');
  useOnScreen('Tab', TABS[tab as keyof typeof TABS]);
  const clearSelection = useCallback(() => onSelect(null), [onSelect]);

  // Pause bands sit on the same clock as the timeline's marks (a fork's own steps move back).
  const pauses = useMemo(() => {
    const shift = forkShiftMs(detail.events, detail.start_seq);
    return pausesOf(onForkClock(detail.events, detail.start_seq), Date.now() - shift);
  }, [detail.events, detail.start_seq]);
  const study = useMemo(() => studyOf(detail.events), [detail.events]);
  const rows = useMemo(() => logRows(lanes, models), [lanes, models]);
  const { filter, setFilter, matches } = useLogFilter(rows);
  const filters = <LogFilters rows={rows} filter={filter} setFilter={setFilter} shown={matches?.size ?? null} />;
  return (
    <div className="flex min-w-0 flex-col gap-3">
      {study && <BestSoFar s={study} selected={selected} onSelect={onSelect} />}
      <NeedsAHuman events={detail.events} onSelect={onSelect} />
      <Panel>
        <Tabs value={tab} onValueChange={setTab}>
          <div className="flex items-center gap-3 border-b border-line pl-3">
            <TabsList className="shadow-none">{Object.entries(TABS).map(([id, label]) => <TabsTrigger key={id} value={id}>{label}</TabsTrigger>)}</TabsList>
          </div>
          <TabsContent value="timeline">{filters}<ActionTimeline onClear={clearSelection} lanes={lanes} team={detail.team} span={span} selected={selected} onSelect={onSelect} models={models} onModels={setModels} live={live} pauses={pauses} matches={matches} /></TabsContent>
          <TabsContent value="log">{filters}<EventLog rows={rows} matches={matches} span={span} selected={selected} onSelect={onSelect} /></TabsContent>
          <TabsContent value="coordination"><Coordination events={detail.events} onSelect={onSelect} /></TabsContent>
          <TabsContent value="agent"><AgentInspector events={detail.events} team={detail.team} startSeq={detail.start_seq} selected={selected} onSelect={onSelect} /></TabsContent>
        </Tabs>
      </Panel>
      {selected != null && <Panel><PanelHeader title={<Hint hint={TRACE_HINT}>Trace</Hint>} /><Waterfall events={detail.events} selected={selected} onSelect={onSelect} /></Panel>}
    </div>
  );
}

/**
 * Selection (the address's `?step=`, shared with the process and world views), the rewind panel
 * (`?fork=1`, opened from the run's ⋯) and the notice, reset whenever the branch changes.
 */
function useRunView(branchId: string, timeline: Timeline, models: boolean) {
  const [sp, setSp] = useSearchParams();
  const loc = useLocation();
  const [selected, setSelected] = useStepParam();
  const [notice, setNotice] = useState<string | null>((loc.state as { notice?: string } | null)?.notice ?? null);
  useEffect(() => { setNotice((loc.state as { notice?: string } | null)?.notice ?? null); }, [branchId]); // eslint-disable-line react-hooks/exhaustive-deps
  const rows = useMemo(() => logRows(timeline.lanes, models), [timeline.lanes, models]);
  const { matches } = useLogFilter(rows);
  const order = useMemo(() => matches ? timeline.order.filter((seq) => matches.has(seq)) : timeline.order, [timeline.order, matches]);
  useStepKeys(order, timeline.lanes, setSelected);
  const setForking = (on: boolean) => setSp((prev) => { const out = new URLSearchParams(prev); if (on) out.set('fork', '1'); else { out.delete('fork'); out.delete('change'); } return out; }, { replace: true });
  return { selected, setSelected, order, forking: sp.get('fork') === '1', setForking, notice, setNotice, autoRows: sp.get('rows') === '1', choice: forkChoiceOf(sp.get('change')) };
}

export default function Run() {
  const { runId = '', branchId = '' } = useParams();
  const { detail, siblings, error, reload } = useBranch(branchId, runId, { lean: true });
  const [models, setModels] = useState(true);
  const nameOf = useTaskNames();
  const timeline = useTimeline(detail, models);
  const v = useRunView(branchId, timeline, models);
  const [expanded, setExpanded] = useExpanded();
  const title = detail ? nameOf(taskOf(detail.events)) || 'Run' : 'Run';
  useRunCrumbs({ runId, branchId, siblings, title });
  if (!detail) return <PageGate title="Run" label="Loading the run's steps…" rows={5} error={error} onRetry={reload} />;
  const event = detail.events.find((e) => e.seq === v.selected) ?? null;
  return (
    <>
      <Header runId={runId} detail={detail} siblings={siblings} title={title} step={v.selected} />
      <PageBody>
        {v.notice && <Notice onDismiss={() => v.setNotice(null)}>{v.notice}</Notice>}
        <RunErrorBanner error={error} onRetry={reload} />
        <RunSwitcher runId={runId} detail={detail} siblings={siblings} />
        <RunReview d={detail} onStep={v.setSelected} />
        <Split storageKey="shakedown.run.side" expanded={expanded} main={<Main detail={detail} timeline={timeline} selected={v.selected} onSelect={v.setSelected} models={models} setModels={setModels} />}
          side={<Side runId={runId} detail={detail} event={event} forking={v.forking} setForking={v.setForking} autoRows={v.autoRows} choice={v.choice} onSelect={v.setSelected} order={v.order} lanes={timeline.lanes} expanded={expanded} onExpand={setExpanded} />} />
        <More detail={detail} />
      </PageBody>
    </>
  );
}
