// A `delegate` call: a row per subagent with its state, what it does now, its steps and its cost;
// once it ended, the row opens to its answer, its claims with their evidence, and what is still
// open. Every row stays in view, so a subagent that failed is never folded away.
import {
  Ban, Check, ChevronRight, CircleDashed, Clock, LoaderCircle, Network, ShieldAlert, ShieldCheck, Square, X,
} from 'lucide-react';
import { memo, useMemo, useState } from 'react';
import Markdown from '@/components/Markdown';
import { Tag } from '@/components/ui/status';
import { runs as fetchRuns } from '@/api/runs';
import { useQuery } from '@/hooks/useQuery';
import { cn } from '@/lib/cn';
import { usd } from '@/lib/format';
import { plural } from '@/lib/plural';
import type { ToolItem } from '@/model/assistant';
import {
  type Claim, type Quote, type Report, type Subagent, type Tone, delegationOf, isOpen, quoteProblem, quotedBranches, runOfBranch,
  shortTask, stateLine, stepPage, unverifiedWhy,
} from './delegation';
import { PageLink } from './PageLink';
import { toolTitle } from './toolTitles';
import { seconds } from './usageText';

const TONES: Record<Tone, string> = { quiet: 'text-faint', warn: 'text-warn', alarm: 'text-alarm' };
const ICON = 'size-3.5 shrink-0';

function StateIcon({ state }: { state: string }) {
  switch (state) {
    case 'waiting': return <Clock aria-hidden="true" className={cn(ICON, 'text-faint')} />;
    case 'working': return <LoaderCircle aria-hidden="true" className={cn(ICON, 'text-copper motion-safe:animate-spin')} />;
    case 'reported': return <Check aria-hidden="true" className={cn(ICON, 'text-faint')} />;
    case 'failed': return <X aria-hidden="true" className={cn(ICON, 'text-alarm')} />;
    case 'stopped': return <Square aria-hidden="true" className={cn(ICON, 'text-warn')} />;
    default: return <CircleDashed aria-hidden="true" className={cn(ICON, 'text-faint')} />;
  }
}

function CallIcon({ state }: { state: ToolItem['state'] }) {
  switch (state) {
    case 'waiting': case 'running': return <LoaderCircle aria-hidden="true" className={cn(ICON, 'text-copper motion-safe:animate-spin')} />;
    case 'failed': return <X aria-hidden="true" className={cn(ICON, 'text-alarm')} />;
    case 'denied': return <Ban aria-hidden="true" className={cn(ICON, 'text-faint')} />;
    case 'stopped': return <Square aria-hidden="true" className={cn(ICON, 'text-faint')} />;
    default: return <Network aria-hidden="true" className={cn(ICON, 'text-faint')} />;
  }
}

/** Each branch the quotes name, with its run: a step's page needs both. Read only once there are quotes. */
function useRunsOf(branches: string[]): Map<string, string> {
  const runs = useQuery(branches.length ? `assistant-runs:${branches.join(',')}` : null, fetchRuns, { shared: true });
  return useMemo(() => runOfBranch(runs.data ?? []), [runs.data]);
}

function Part({ label, children }: { label: string; children: React.ReactNode }) {
  return <section className="grid min-w-0 gap-1"><h5 className="text-2xs font-medium text-faint">{label}</h5>{children}</section>;
}

const LONG_TEXT = 600;
const LONG_LINES = 8;

/** A model's text, folded when it is long. */
function Folded({ text }: { text: string }) {
  const [all, setAll] = useState(false);
  const long = text.length > LONG_TEXT || text.split('\n').length > LONG_LINES;
  return (
    <div className="grid justify-items-start gap-1">
      <div className={cn('w-full min-w-0', long && !all && 'max-h-28 overflow-hidden [mask-image:linear-gradient(to_bottom,black_55%,transparent)]')}>
        <Markdown text={text} appLinks className="text-xs" />
      </div>
      {long && <button type="button" aria-expanded={all} onClick={() => setAll(!all)} className="text-2xs text-accent underline-offset-2 hover:underline">{all ? 'Show less' : 'Show all'}</button>}
    </div>
  );
}

function Evidence({ q, runs }: { q: Quote; runs: Map<string, string> }) {
  const where = q.step !== null ? `Step ${q.step}` : 'A step';
  return (
    <li className="grid min-w-0 gap-0.5">
      {q.quote && <blockquote tabIndex={0} className="max-h-32 overflow-auto font-mono text-2xs break-words whitespace-pre-wrap">“{q.quote}”</blockquote>}
      <p className="flex min-w-0 flex-wrap gap-x-1.5 text-2xs text-faint">
        <PageLink to={stepPage(q, runs)} className="font-medium">{where}</PageLink>
        {q.branch && <span className="font-mono break-all">{q.branch}</span>}
      </p>
      {q.problem && <p className="text-2xs break-words text-warn">{quoteProblem(q)}</p>}
    </li>
  );
}

function ClaimView({ c, runs }: { c: Claim; runs: Map<string, string> }) {
  return (
    <li className={cn('grid min-w-0 gap-1.5 border-l-2 pl-3', c.verified ? 'border-line-strong' : 'border-warn')}>
      <p className="text-xs break-words">
        {c.verified
          ? <ShieldCheck aria-label="Verified" role="img" className="mr-1 inline size-3.5 align-[-3px] text-ok" />
          : <Tag tone="warn" className="mr-1.5 align-[1px]"><ShieldAlert aria-hidden="true" className="size-3" />Unverified</Tag>}
        {c.claim}
      </p>
      {!c.verified && <p className="text-2xs break-words text-warn">{unverifiedWhy(c)}</p>}
      {c.evidence.length > 0 && <ul className="grid gap-2">{c.evidence.map((q, i) => <Evidence key={i} q={q} runs={runs} />)}</ul>}
    </li>
  );
}

function ReportView({ report, runs }: { report: Report; runs: Map<string, string> }) {
  return (
    <>
      {report.answer && <Part label="Answer"><Folded text={report.answer} /></Part>}
      {report.claims.length > 0 && (
        <Part label="Claims, each checked against the record"><ul className="grid gap-3">{report.claims.map((c, i) => <ClaimView key={i} c={c} runs={runs} />)}</ul></Part>
      )}
      {report.openQuestions.length > 0 && (
        <Part label="Open questions"><ul className="grid list-disc gap-1 pl-4 text-xs break-words">{report.openQuestions.map((q, i) => <li key={i}>{q}</li>)}</ul></Part>
      )}
    </>
  );
}

/** What one subagent came to: its report, or why it has none and what it found. */
function Details({ s, runs }: { s: Subagent; runs: Map<string, string> }) {
  return (
    <div className="grid min-w-0 gap-3 pt-1 pr-3 pb-3 pl-8.5">
      <Part label="Task"><p className="text-xs break-words whitespace-pre-wrap text-muted">{s.task || 'No task was given.'}</p></Part>
      {s.error && <Part label="Why it has no report"><p className="text-xs break-words text-alarm">{s.error}</p></Part>}
      {s.report && <ReportView report={s.report} runs={runs} />}
      {s.found && <Part label="What it found"><Folded text={s.found} /></Part>}
      {!s.report && !s.found && !s.error && <p className="text-xs text-faint">It left nothing to show.</p>}
    </div>
  );
}

/** Its steps over its cost, so the numbers keep their place as they grow. */
function Numbers({ s }: { s: Subagent }) {
  return (
    <span className="grid shrink-0 justify-items-end text-2xs leading-4 text-faint tabular-nums">
      <span>{s.steps !== null ? plural(s.steps, 'step') : ''}</span>
      <span>{s.cost !== null ? usd(s.cost) : ''}</span>
    </span>
  );
}

function Row({ s, runs }: { s: Subagent; runs: Map<string, string> }) {
  const [open, setOpen] = useState(false);
  const line = stateLine(s);
  const ended = !isOpen(s.state);
  const head = (
    <>
      <span className="pt-0.5"><StateIcon state={s.state} /></span>
      <span className="grid min-w-0 flex-1 leading-4">
        <span className="flex min-w-0 items-baseline gap-2">
          <span className="max-w-[55%] shrink-0 truncate font-mono text-xs font-medium text-fg">{s.agent}</span>
          <span className="min-w-0 flex-1 truncate text-xs text-muted" title={s.task}>{shortTask(s.task)}</span>
        </span>
        <span className={cn('truncate text-2xs', TONES[line.tone])}>{line.text}</span>
      </span>
      <Numbers s={s} />
      <ChevronRight aria-hidden="true" className={cn(ICON, 'mt-0.5 text-faint motion-safe:transition-transform', !ended && 'invisible', open && 'rotate-90')} />
    </>
  );
  const box = 'flex w-full min-w-0 items-start gap-2 px-3 py-2 text-left';
  return (
    <li className="min-w-0">
      {ended
        ? <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className={cn(box, 'hover:bg-hover')}>{head}</button>
        : <div className={box}>{head}</div>}
      {ended && open && <Details s={s} runs={runs} />}
    </li>
  );
}

/** Under the title: how far they are while they work, else what went wrong or how long it took. */
function meta(tool: ToolItem, subagents: Subagent[]): string {
  if (tool.state === 'waiting' || tool.state === 'running') return `${subagents.filter((s) => !isOpen(s.state)).length} of ${subagents.length} done`;
  const failed = subagents.filter((s) => s.state === 'failed').length;
  const cost = subagents.reduce((sum, s) => sum + (s.cost ?? 0), 0);
  return [failed && `${failed} failed`, tool.state === 'stopped' && 'Stopped', tool.seconds && seconds(tool.seconds), cost > 0 && usd(cost)].filter(Boolean).join(' · ');
}

export default memo(function DelegateCard({ tool }: { tool: ToolItem }) {
  const { subagents, cut } = delegationOf(tool);
  const runs = useRunsOf(quotedBranches(subagents));
  const title = toolTitle(tool);
  return (
    <article aria-label={title} className="min-w-0 overflow-hidden rounded-lg border border-line bg-surface">
      <header className="flex min-w-0 items-center gap-2 px-3 py-2 text-xs text-muted">
        <CallIcon state={tool.state} />
        <span className="min-w-0 flex-1 truncate" title={title}>{title}</span>
        <span className="shrink-0 text-2xs text-faint tabular-nums">{meta(tool, subagents)}</span>
      </header>
      <ol aria-label="Subagents" className="divide-y divide-line border-t border-line">
        {subagents.map((s, at) => <Row key={at} s={s} runs={runs} />)}
      </ol>
      {cut && <p className="border-t border-line px-3 py-2 text-2xs text-faint">Their reports were too long to show here.</p>}
    </article>
  );
});
