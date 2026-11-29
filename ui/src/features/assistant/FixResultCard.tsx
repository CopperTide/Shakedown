// A tested fix: the reruns with it against those without it, side by side.
import { FlaskConical } from 'lucide-react';
import { Link } from 'react-router-dom';
import { cn } from '@/lib/cn';
import { duration, usd } from '@/lib/format';
import { type Mark, mark, runMark } from '@/lib/mark';
import type { BranchStatus } from '@/model/types';
import { changeLines } from './changes';
import ChangeList from './ChangeList';
import { PageLink } from './PageLink';
import { type Arm, type FixResult, type Rerun, mean } from './results';

const markOf = (status: string): Mark => (status === 'unknown' ? mark('?', 'Unknown') : runMark(status as BranchStatus));

/** A rerun as a square with its glyph; it opens the rerun. */
function RerunMark({ rerun, label }: { rerun: Rerun; label: string }) {
  const m = markOf(rerun.status);
  const name = `${label}: ${m.word}`;
  const look = cn('grid size-7 place-items-center rounded-sm border font-mono text-xs',
    rerun.status === 'passed' ? 'border-fg bg-fg text-bg' : m.abnormal ? 'border-alarm bg-alarm-soft text-alarm' : 'border-line-strong text-muted');
  if (!rerun.page) return <span role="img" aria-label={name} title={name} className={look}>{m.glyph}</span>;
  return <Link to={rerun.page} aria-label={name} title={name} className={cn(look, 'hover:opacity-80')}>{m.glyph}</Link>;
}

function Side({ title, arm }: { title: string; arm: Arm }) {
  const [cost, time] = [mean(arm.reruns.map((r) => r.cost)), mean(arm.reruns.map((r) => r.seconds))];
  return (
    <section aria-label={title} className="grid min-w-0 content-start gap-2 px-4 py-3">
      <h4 className="text-xs font-medium text-muted">{title}</h4>
      <p className="text-lg leading-tight font-semibold tabular-nums">{arm.scored ? `${arm.passed} of ${arm.scored} passed` : 'None scored'}</p>
      {arm.notScored > 0 && <p className="text-xs text-muted">{arm.notScored} not scored</p>}
      <ul className="flex flex-wrap gap-1">
        {arm.reruns.map((r, i) => <li key={r.branch || i}><RerunMark rerun={r} label={`Rerun ${i + 1} ${title.toLowerCase()}`} /></li>)}
      </ul>
      <dl className="grid gap-0.5 text-xs">
        <div className="flex flex-wrap gap-x-1"><dt className="text-faint">Average cost</dt><dd className="tabular-nums">{cost === null ? '–' : usd(cost)}</dd></div>
        <div className="flex flex-wrap gap-x-1"><dt className="text-faint">Average time</dt><dd className="tabular-nums">{duration(time)}</dd></div>
      </dl>
    </section>
  );
}

export default function FixResultCard({ r }: { r: FixResult }) {
  const lines = changeLines(r.fix);
  return (
    <article aria-label="Tested fix" className="min-w-0 overflow-hidden rounded-lg border border-line-strong bg-surface shadow-panel">
      <header className="grid gap-1 px-4 py-3">
        <p className="flex items-center gap-2 text-2xs font-medium text-faint"><FlaskConical aria-hidden="true" className="size-3.5 text-copper" />Tested fix</p>
        {r.why && <h3 className="text-sm font-semibold break-words">{r.why}</h3>}
        {r.from.step !== null && <p className="text-xs text-muted">Rerun from step {r.from.step}{r.from.why && `: ${r.from.why}`}</p>}
        {r.original && <p className="text-xs text-muted"><PageLink to={r.original.page}>Original run</PageLink>{r.original.status && `: ${markOf(r.original.status).word}`}</p>}
      </header>
      <div className="grid grid-cols-2 divide-x divide-line border-y border-line">
        <Side title="With the fix" arm={r.withFix} />
        <Side title="Without the fix" arm={r.withoutFix} />
      </div>
      <div className="grid gap-2.5 px-4 py-3">
        {lines.length > 0 && <ChangeList lines={lines} />}
        {r.note && <p className="text-xs break-words text-muted">{r.note}</p>}
      </div>
    </article>
  );
}
