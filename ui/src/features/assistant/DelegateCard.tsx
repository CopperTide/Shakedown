// A `delegate` call: a row per subagent with its state, what it does now, its steps and its cost;
// once it ended, the row opens to its answer, its claims with their evidence, and what is still
// open. Every row stays in view, so a subagent that failed is never folded away.
import {
  Ban, Check, ChevronRight, CircleDashed, Clock, LoaderCircle, Network, ShieldAlert, ShieldCheck, Square, X,
} from 'lucide-react';
import { memo, useState } from 'react';
import Markdown from '@/components/Markdown';
import { Tag } from '@/components/ui/status';
import { readDocs } from '@/api/assistant';
import { useQuery } from '@/hooks/useQuery';
import { cn } from '@/lib/cn';
import { usd } from '@/lib/format';
import { plural } from '@/lib/plural';
import type { ToolItem } from '@/model/assistant';
import {
  type Checked, type Claim, type Quote, type Report, type Subagent, type Tone, checkedText, delegationOf, isOpen, leftOutText,
  quoteProblem, shortTask, stateLine, unverifiedWhy,
} from './delegation';
import EvidenceMark from './EvidenceMark';
import { PageLink } from './PageLink';
import { toolTitle } from './toolTitles';
import { seconds } from './usageText';

/** Said once per card: what a checked claim proves, and what it doesn't. */
const CHECKED_MEANS = 'A checked quote is written in the record where it says. That doesn’t prove the claim.';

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

const TEXT = 'max-h-32 overflow-auto font-mono text-2xs break-words whitespace-pre-wrap';

/** The lines a docs quote was found in, read when the person opens them: the docs have no page in the app. */
function DocsLines({ address }: { address: string }) {
  const read = useQuery(`assistant-docs:${address}`, () => readDocs(address), { shared: true });
  if (read.error) return <p className="text-2xs break-words text-alarm">These lines couldn’t be read: {read.error}</p>;
  if (!read.data) return <p className="text-2xs text-faint">Reading the lines…</p>;
  const { lines: [from, to], note, text } = read.data;
  return (
    <div className="grid min-w-0 gap-0.5 border-l border-line pl-2">
      <pre tabIndex={0} aria-label={`Lines ${from} to ${to}`} className={TEXT}>{text}</pre>
      {note && <p className="text-2xs text-faint">{note}</p>}
    </div>
  );
}

/** Where a quote is from, as a link once shaked found it there; for the docs, a button that shows the lines. */
function Where({ q, open, setOpen }: { q: Quote; open: boolean; setOpen: (open: boolean) => void }) {
  const s = q.source;
  if (s.kind === 'step') {
    return <><PageLink to={q.page} className="font-medium">{s.step !== null ? `Step ${s.step}` : 'A step'}</PageLink>{s.branch && <span className="font-mono break-all">{s.branch}</span>}</>;
  }
  if (s.kind === 'results') return <><PageLink to={q.page} className="font-medium">Results</PageLink>{s.experiment && <span className="font-mono break-all">{s.experiment}</span>}</>;
  const lines = s.from !== null && s.to !== null ? (s.from === s.to ? `line ${s.from}` : `lines ${s.from}–${s.to}`) : '';
  const name = [s.file || 'The docs', lines].filter(Boolean).join(', ');
  if (!q.page) return <span className="font-mono break-all">{name}</span>;
  return (
    <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="font-mono break-all text-accent underline-offset-2 hover:underline">
      {name}
    </button>
  );
}

function Evidence({ q }: { q: Quote }) {
  const [open, setOpen] = useState(false);
  return (
    <li className="grid min-w-0 gap-0.5">
      {/* Isolated: right-to-left letters in a quote can't move the marks or words around it. */}
      {q.quote && <blockquote tabIndex={0} className={TEXT}>“<bdi>{q.quote}</bdi>”</blockquote>}
      <p className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-0.5 text-2xs text-faint">
        <Where q={q} open={open} setOpen={setOpen} />
        {q.common && <EvidenceMark kind="common" />}
        {q.shortened && <EvidenceMark kind="shortened" />}
      </p>
      {open && q.source.kind === 'docs' && q.page && <DocsLines address={q.page} />}
      {q.problem && <p className="text-2xs break-words text-warn">{quoteProblem(q)}</p>}
    </li>
  );
}

function ClaimView({ c }: { c: Claim }) {
  return (
    <li className={cn('grid min-w-0 gap-1.5 border-l-2 pl-3', c.verified ? 'border-line-strong' : 'border-warn')}>
      <p className="text-xs break-words">
        {c.verified
          ? <ShieldCheck aria-label="Verified" role="img" className="mr-1 inline size-3.5 align-[-3px] text-ok" />
          : <Tag tone="warn" className="mr-1.5 align-[1px]"><ShieldAlert aria-hidden="true" className="size-3" />Unverified</Tag>}
        <bdi>{c.claim}</bdi>
        {c.shortened && <EvidenceMark kind="shortened" className="ml-1.5 align-[1px]" />}
      </p>
      {!c.verified && <p className="text-2xs break-words text-warn">{unverifiedWhy(c)}</p>}
      {c.quotes.length > 0 && <ul className="grid gap-2">{c.quotes.map((q, i) => <Evidence key={i} q={q} />)}</ul>}
    </li>
  );
}

function ReportView({ report, checked }: { report: Report; checked: Checked | null }) {
  const leftOut = leftOutText(report);
  return (
    <>
      {report.answer && <Part label="Answer"><Folded text={report.answer} /></Part>}
      {checked && <p className={cn('text-xs', checked.verified < checked.claims ? 'text-warn' : 'text-muted')}>{checkedText(checked)}</p>}
      {report.claims.length > 0 && (
        <Part label="Claims"><ul className="grid gap-3">{report.claims.map((c, i) => <ClaimView key={i} c={c} />)}</ul></Part>
      )}
      {leftOut && <p className="text-2xs text-faint">{leftOut}</p>}
      {report.openQuestions.length > 0 && (
        <Part label="Open questions"><ul className="grid list-disc gap-1 pl-4 text-xs break-words">{report.openQuestions.map((q, i) => <li key={i}>{q}</li>)}</ul></Part>
      )}
    </>
  );
}

/** What one subagent came to: its report, or why it has none and what it found. */
function Details({ s }: { s: Subagent }) {
  return (
    <div className="grid min-w-0 gap-3 pt-1 pr-3 pb-3 pl-8.5">
      <Part label="Task"><p className="text-xs break-words whitespace-pre-wrap text-muted">{s.task || 'No task was given.'}</p></Part>
      {s.error && <Part label="Why it has no report"><p className="text-xs break-words text-alarm">{s.error}</p></Part>}
      {s.report && <ReportView report={s.report} checked={s.checked} />}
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

function Row({ s }: { s: Subagent }) {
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
      {ended && open && <Details s={s} />}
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
  const title = toolTitle(tool);
  return (
    <article aria-label={title} className="min-w-0 overflow-hidden rounded-lg border border-line bg-surface">
      <header className="flex min-w-0 items-center gap-2 px-3 py-2 text-xs text-muted">
        <CallIcon state={tool.state} />
        <span className="min-w-0 flex-1 truncate" title={title}>{title}</span>
        <span className="shrink-0 text-2xs text-faint tabular-nums">{meta(tool, subagents)}</span>
      </header>
      <ol aria-label="Subagents" className="divide-y divide-line border-t border-line">
        {subagents.map((s, at) => <Row key={at} s={s} />)}
      </ol>
      {cut && <p className="border-t border-line px-3 py-2 text-2xs text-faint">Their reports were too long to show here.</p>}
      {subagents.some((s) => s.checked?.claims) && <p className="border-t border-line px-3 py-2 text-2xs text-faint">{CHECKED_MEANS}</p>}
    </article>
  );
});
