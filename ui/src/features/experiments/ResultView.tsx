// What an experiment came to, on its page: Watch, Timeline and Compare; a line per setup when it
// has several; each run's fork tree with its result run marked; and the checks as a pass/fail grid.
import { Eye, GitCompareArrows, ListTree } from 'lucide-react';
import { Link } from 'react-router-dom';
import { Pieces, SaidMark } from '@/components/marks';
import { Button } from '@/components/ui/button';
import { Hint } from '@/components/ui/hint';
import { Panel } from '@/components/ui/panel';
import { cn } from '@/lib/cn';
import { fmt } from '@/lib/format';
import { saidOf } from '@/lib/status';
import type { Experiment } from '@/model/experiment';
import type { RunRow, SetupReport } from '@/model/report';
import { checkLabel } from './model';
import { type Summary, type TreeLine, experimentSaid, piecesOf, rowSaid, summaryOf, treeOf } from './summary';

/** What Compare opens: the setups side by side, else this and the attempt before; nothing without either. */
export const compareIds = (e: Experiment, before?: string): string[] => (e.setups.length > 1 ? [e.id] : before ? [e.id, before] : []);

/** Watch opens the result run's world, Timeline its run page; Compare the setups side by side, or this and the attempt before. */
export function ResultActions({ sm, compare }: { sm: Summary; compare: string[] }) {
  const r = sm.result;
  const link = (to: string | null, icon: React.ReactNode, label: string, primary = false) => (to
    ? <Button asChild variant={primary ? 'primary' : 'default'}><Link to={to}>{icon}{label}</Link></Button>
    : <Button variant={primary ? 'primary' : 'default'} disabled>{icon}{label}</Button>);
  return (
    <div className="flex flex-wrap gap-2">
      {link(r && `/world/${r.runId}/${r.branchId}`, <Eye />, 'Watch', true)}
      {link(r && `/runs/${r.runId}/${r.branchId}`, <ListTree />, 'Timeline')}
      {link(compare.length ? `/experiments/compare?ids=${compare.join(',')}` : null, <GitCompareArrows />, 'Compare')}
    </div>
  );
}

/** One line of a run's tree: Run n or Fork, its status, world time, its own spend, and ◂ result. */
function TreeRow({ runId, line, n }: { runId: string | null; line: TreeLine; n: number }) {
  const { fork, depth, result } = line;
  const said = saidOf(fork);
  const name = depth === 0 ? `Run ${n}` : 'Fork';
  const body = (
    <>
      <span className="flex min-w-0 flex-1 flex-wrap items-center gap-x-1.5 gap-y-0.5" style={{ paddingLeft: depth * 12 }}>
        {depth > 0 && <span aria-hidden="true" className="text-faint">└</span>}
        <span className="w-11 shrink-0 text-sm">{name}</span>
        <SaidMark said={said} />
        {fork.world_end && <Hint hint="World time at its last step" className="text-xs text-muted tabular-nums">{fork.world_end}</Hint>}
        {said.status === 'done' && fork.checks_total > 0 && <Hint hint="Checks passed" className="text-xs text-muted tabular-nums">{fork.checks_passed}/{fork.checks_total}</Hint>}
      </span>
      <span className="flex shrink-0 items-center gap-3">
        {result && <Hint hint="The run this experiment is scored from" className="text-xs font-medium text-copper">◂ result</Hint>}
        <span className="w-14 text-right text-xs text-muted tabular-nums">{fork.cost_usd != null ? fmt(fork.cost_usd, 'usd') : '–'}</span>
      </span>
    </>
  );
  const look = cn('flex items-center gap-3 px-4 py-2', result && 'bg-accent-soft/40');
  return runId
    ? <Link to={`/runs/${runId}/${fork.branch_id}`} className={cn(look, 'hover:bg-hover')}>{body}</Link>
    : <div className={look}>{body}</div>;
}

/** A run that has not started: Run n and its status. */
function Waiting({ row, n }: { row: RunRow; n: number }) {
  return <div className="flex items-center gap-3 px-4 py-2"><span className="w-12 text-sm">Run {n}</span><SaidMark said={rowSaid(row)} /></div>;
}

function SetupRuns({ s, titled }: { s: SetupReport; titled: boolean }) {
  return (
    <div className="divide-y divide-line">
      {titled && <h3 className="px-4 py-2 text-xs font-semibold text-muted">{s.name}</h3>}
      {s.runs.map((r, i) => {
        const tree = treeOf(r);
        return (
          <div key={`${r.task_id}/${r.variant ?? 0}/${r.repeat}`}>
            {tree.length ? tree.map((l) => <TreeRow key={l.fork.branch_id} runId={r.run_id} line={{ ...l, result: l.result && tree.length > 1 }} n={i + 1} />) : <Waiting row={r} n={i + 1} />}
          </div>
        );
      })}
    </div>
  );
}

/** Every run's fork tree, setup by setup. */
export function RunsTree({ e }: { e: Experiment }) {
  return (
    <Panel>
      <h2 className="border-b border-line px-4 py-2.5 text-sm font-semibold"><Hint hint="Each run with its forks. A run is scored from the one that reached the end.">Runs</Hint></h2>
      <div className="divide-y divide-line">{e.setups.map((s) => <SetupRuns key={s.id} s={s} titled={e.setups.length > 1} />)}</div>
    </Panel>
  );
}

/** With several setups, each in a line: its name, status and figures. */
export function SetupLines({ e }: { e: Experiment }) {
  if (e.setups.length < 2) return null;
  return (
    <Panel className="divide-y divide-line">
      {e.setups.map((s) => {
        const sm = summaryOf({ ...e, setups: [s] });
        return (
          <div key={s.id} className="flex flex-wrap items-center gap-x-3 gap-y-1 px-4 py-2.5">
            <span className="min-w-0 flex-1 truncate text-sm font-medium">{s.name}</span>
            <SaidMark said={experimentSaid(e, s.runs)} />
            <Pieces pieces={piecesOf(sm, 'page')} />
          </div>
        );
      })}
    </Panel>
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

/** The checks as a grid of short names, ✓ or ✗; the name and detail on hover. */
export function ChecksGrid({ e }: { e: Experiment }) {
  const cells = checkCells(e);
  if (!cells.length) return null;
  return (
    <Panel>
      <h2 className="border-b border-line px-4 py-2.5 text-sm font-semibold">Checks</h2>
      <ul className="grid gap-x-4 gap-y-1.5 p-4 sm:grid-cols-2 lg:grid-cols-3">
        {cells.map((c) => {
          const ok = c.passed === c.runs;
          return (
            <li key={c.name} className="flex min-w-0 items-center gap-2 text-sm">
              <span aria-hidden="true" className={cn('w-3 shrink-0 text-center font-mono text-xs', ok ? 'text-muted' : 'font-semibold text-alarm')}>{ok ? '✓' : '✗'}</span>
              <Hint hint={[c.name, c.detail].filter(Boolean).join('\n')} className={cn('min-w-0 truncate', !ok && 'text-fg')}>{checkLabel(c.name)}</Hint>
              {c.safety && <span className="text-2xs text-faint">safety</span>}
              {c.runs > 1 && <span className="ml-auto text-xs text-muted tabular-nums">{c.passed}/{c.runs}</span>}
            </li>
          );
        })}
      </ul>
    </Panel>
  );
}

/** The experiment's results: the actions, the setups, the runs and the checks. */
export default function ResultView({ e, compare }: { e: Experiment; compare: string[] }) {
  const sm = summaryOf(e);
  return (
    <>
      <ResultActions sm={sm} compare={compare} />
      <SetupLines e={e} />
      <RunsTree e={e} />
      <ChecksGrid e={e} />
    </>
  );
}

/** The status and figures a page header shows for `e`. */
export function headerOf(e: Experiment) {
  const sm = summaryOf(e);
  return { status: <SaidMark said={sm.said} />, meta: <Pieces pieces={piecesOf(sm, 'page')} /> };
}
