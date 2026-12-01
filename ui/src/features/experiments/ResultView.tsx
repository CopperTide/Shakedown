// What an experiment came to, on its page: Watch, Timeline and Compare as tabs; a line per setup
// when it has several; each run's fork tree with its result run marked; the failed checks in full,
// and the passed ones folded behind one line.
import { ChevronRight, CornerDownRight } from 'lucide-react';
import { Fragment } from 'react';
import { Link } from 'react-router-dom';
import { Pieces, SaidMark } from '@/components/marks';
import { Section } from '@/components/ui/card';
import { Hint } from '@/components/ui/hint';
import { MarkIcon } from '@/components/ui/mark-icon';
import { Tag } from '@/components/ui/status';
import { TabLink, TabLinks } from '@/components/ui/tabs';
import { cn } from '@/lib/cn';
import { fmt } from '@/lib/format';
import { STATUS_MARK, saidOf } from '@/lib/status';
import type { Experiment } from '@/model/experiment';
import type { RunRow, SetupReport } from '@/model/report';
import { Fold } from './Fold';
import { checkLabel } from './model';
import { type Summary, type TreeLine, experimentSaid, piecesOf, rowSaid, summaryOf, treeOf } from './summary';

/** What Compare opens: the setups side by side, else this and the attempt before; nothing without either. */
export const compareIds = (e: Experiment, before?: string): string[] => (e.setups.length > 1 ? [e.id] : before ? [e.id, before] : []);

/** A view that can't open yet: drawn like a tab, faint, not a link. */
function NoTab({ label }: { label: string }) {
  return <span aria-disabled="true" className="-mb-px shrink-0 border-b-2 border-transparent py-2 text-sm font-medium whitespace-nowrap text-faint max-sm:py-3">{label}</span>;
}

/** Watch opens the result run's world, Timeline its run page; Compare the setups side by side, or this and the attempt before. Views, so tabs. */
export function ResultTabs({ sm, compare }: { sm: Summary; compare: string[] }) {
  const r = sm.result;
  const tab = (to: string | null, label: string) => (to ? <TabLink active={false} to={to}>{label}</TabLink> : <NoTab label={label} />);
  return (
    <TabLinks label="Views">
      {tab(r && `/world/${r.runId}/${r.branchId}`, 'Watch')}
      {tab(r && `/runs/${r.runId}/${r.branchId}`, 'Timeline')}
      {tab(compare.length ? `/experiments/compare?ids=${compare.join(',')}` : null, 'Compare')}
    </TabLinks>
  );
}

/** One row of a run's tree: Run n or Fork, its status, world time, its own spend, and Result on the run it is scored from. */
function TreeRow({ runId, line, n }: { runId: string | null; line: TreeLine; n: number }) {
  const { fork, depth, result } = line;
  const said = saidOf(fork);
  const name = depth === 0 ? `Run ${n}` : 'Fork';
  const body = (
    <>
      <span className="flex min-w-0 flex-1 flex-wrap items-center gap-x-2 gap-y-1" style={{ paddingLeft: depth * 12 }}>
        {depth > 0 && <CornerDownRight aria-hidden="true" className="size-4 shrink-0 text-faint" />}
        <span className="w-12 shrink-0 text-sm">{name}</span>
        <SaidMark said={said} />
        {fork.world_end && <Hint hint="World time at its last step" className="text-xs text-muted tabular-nums">{fork.world_end}</Hint>}
        {said.status === 'done' && fork.checks_total > 0 && <Hint hint="Checks passed" className="text-xs text-muted tabular-nums">{fork.checks_passed}/{fork.checks_total}</Hint>}
      </span>
      <span className="flex shrink-0 items-center gap-3">
        {result && <Hint hint="The run this experiment is scored from"><Tag>Result</Tag></Hint>}
        <span className="w-14 text-right text-sm text-muted tabular-nums">{fork.cost_usd != null ? fmt(fork.cost_usd, 'usd') : '–'}</span>
        {runId && <ChevronRight aria-hidden="true" className="size-4 text-faint" />}
      </span>
    </>
  );
  const look = 'flex min-h-11 items-center gap-3 px-4 py-2';
  return runId
    ? <Link to={`/runs/${runId}/${fork.branch_id}`} className={`${look} hover:bg-hover`}>{body}</Link>
    : <div className={look}>{body}</div>;
}

/** A run that has not started: Run n and its status. */
function Waiting({ row, n }: { row: RunRow; n: number }) {
  return <div className="flex min-h-11 items-center gap-3 px-4 py-2"><span className="w-12 text-sm">Run {n}</span><SaidMark said={rowSaid(row)} /></div>;
}

function SetupRuns({ s, titled }: { s: SetupReport; titled: boolean }) {
  return (
    <div className="divide-y divide-line">
      {titled && <h3 className="px-4 py-2 text-label font-semibold text-muted">{s.name}</h3>}
      {s.runs.map((r, i) => {
        const tree = treeOf(r);
        return (
          <div key={`${r.task_id}/${r.variant ?? 0}/${r.repeat}`} className="divide-y divide-line">
            {tree.length ? tree.map((l) => <TreeRow key={l.fork.branch_id} runId={r.run_id} line={{ ...l, result: l.result && tree.length > 1 }} n={i + 1} />) : <Waiting row={r} n={i + 1} />}
          </div>
        );
      })}
    </div>
  );
}

/** Every run's fork tree, setup by setup: a bordered list of rows you open. */
export function RunsTree({ e }: { e: Experiment }) {
  return (
    <Section title="Runs" hint="Each run with its forks. A run is scored from the one that reached the end.">
      <div className="divide-y divide-line overflow-hidden rounded-lg border border-line bg-surface">
        {e.setups.map((s) => <SetupRuns key={s.id} s={s} titled={e.setups.length > 1} />)}
      </div>
    </Section>
  );
}

/** With several setups, each in a line: its name, status and figures. */
export function SetupLines({ e }: { e: Experiment }) {
  if (e.setups.length < 2) return null;
  return (
    <Section title="Setups">
      <ul className="divide-y divide-line border-y border-line">
        {e.setups.map((s) => {
          const sm = summaryOf({ ...e, setups: [s] });
          return (
            <li key={s.id} className="flex min-h-11 flex-wrap items-center gap-x-3 gap-y-1 py-2">
              <span className="min-w-0 flex-1 truncate text-sm font-medium">{s.name}</span>
              <SaidMark said={experimentSaid(e, s.runs)} />
              <Pieces pieces={piecesOf(sm, 'page')} />
            </li>
          );
        })}
      </ul>
    </Section>
  );
}

interface CheckCell { name: string; passed: number; runs: number; safety: boolean; detail: string }

/** Each check over the runs that reached the end (else those scored at a stop): passed in how many, and its detail. */
/** One run's checks by name, each counted once: failed when any of its entries failed. */
function runChecks(r: RunRow): Map<string, Omit<CheckCell, 'name' | 'runs'> & { passed: number }> {
  const out = new Map<string, Omit<CheckCell, 'name' | 'runs'>>();
  for (const c of r.outcome?.checks ?? []) {
    const was = out.get(c.name);
    out.set(c.name, { passed: c.passed && was?.passed !== 0 ? 1 : 0, safety: !!c.safety, detail: c.detail || was?.detail || '' });
  }
  return out;
}

export function checkCells(e: Experiment): CheckCell[] {
  const cells = new Map<string, CheckCell>();
  const rows = e.setups.flatMap((s) => s.runs);
  const done = rows.filter((r) => rowSaid(r).status === 'done');
  // With none done, the runs scored as they stood (stopped at the spend cap).
  const counted = done.length ? done : rows.filter((r) => r.outcome?.scored);
  for (const [name, c] of counted.flatMap((r) => [...runChecks(r)])) {
    const cell = cells.get(name) ?? { name, passed: 0, runs: 0, safety: c.safety, detail: '' };
    cells.set(name, { ...cell, passed: cell.passed + c.passed, runs: cell.runs + 1, detail: c.detail || cell.detail });
  }
  return [...cells.values()];
}

/** One check: its mark, its name in full (name and detail on hover), Safety, and passed in how many runs. */
function CheckLine({ c }: { c: CheckCell }) {
  const ok = c.passed === c.runs;
  return (
    <li className="flex min-w-0 items-start gap-2 py-1 text-sm">
      <span className="flex h-5 items-center"><MarkIcon glyph={ok ? '✓' : '✗'} className={ok ? 'text-ok' : 'text-alarm'} /></span>
      <Hint hint={[c.name, c.detail].filter(Boolean).join('\n')} className="min-w-0 break-words">{checkLabel(c.name)}</Hint>
      {c.safety && <Tag>Safety</Tag>}
      {c.runs > 1 && <span className="ml-auto text-xs text-muted tabular-nums">{c.passed}/{c.runs}</span>}
    </li>
  );
}

const failedOf = (cells: CheckCell[]) => cells.filter((c) => c.passed < c.runs);
const passedOf = (cells: CheckCell[]) => cells.filter((c) => c.passed === c.runs);

/** The failed checks first, in full at body size: "Failed checks 3 of 17". */
export function FailedChecks({ e }: { e: Experiment }) {
  const cells = checkCells(e);
  const failed = failedOf(cells);
  if (!failed.length) return null;
  return (
    <Section title="Failed checks" description={`${failed.length} of ${cells.length}`}>
      <ul className="flex flex-col">{failed.map((c) => <CheckLine key={c.name} c={c} />)}</ul>
    </Section>
  );
}

/** The passed checks, folded behind one line: "14 passed checks". */
export function PassedChecks({ e }: { e: Experiment }) {
  const passed = passedOf(checkCells(e));
  if (!passed.length) return null;
  return (
    <Fold title={`${passed.length} passed check${passed.length === 1 ? '' : 's'}`}>
      <ul className="flex flex-col">{passed.map((c) => <CheckLine key={c.name} c={c} />)}</ul>
    </Fold>
  );
}

/** The experiment's results: the views, the setups, the runs and the failed checks (the passed ones fold, with the rest, under it). */
export default function ResultView({ e, compare }: { e: Experiment; compare: string[] }) {
  return (
    <>
      <ResultTabs sm={summaryOf(e)} compare={compare} />
      <SetupLines e={e} />
      <RunsTree e={e} />
      <FailedChecks e={e} />
    </>
  );
}

/** The status line under a page's title: its icon and word, why, then the figures, each one's label on hover. */
function StatusLine({ sm }: { sm: Summary }) {
  const { said } = sm;
  const m = STATUS_MARK[said.status];
  // A failure's reason is already the first figure.
  const reason = said.status === 'failed' ? null : said.reason;
  const pieces = [...(reason ? [{ text: reason, hint: m.word }] : []), ...piecesOf(sm, 'page')];
  return (
    <span className={cn('flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-label font-normal tabular-nums', m.abnormal ? 'text-alarm' : 'text-muted')}>
      <MarkIcon glyph={m.glyph} className={cn(said.status === 'running' && 'animate-pulse')} />
      <span>{m.word}</span>
      {pieces.map((p) => (
        <Fragment key={p.hint + p.text}>
          <span aria-hidden="true" className="text-faint">·</span>
          <Hint hint={p.hint}>{p.text}</Hint>
        </Fragment>
      ))}
    </span>
  );
}

/** What a page header shows for `e`: its status line under the title. */
export function headerOf(e: Experiment) {
  return { meta: <StatusLine sm={summaryOf(e)} /> };
}
