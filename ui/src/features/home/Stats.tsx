import { Hint } from '@/components/ui/hint';
import type { WeekStats } from './home';

/** A figure: its label (what it counts on hovering it), the value, and an optional short data line. */
function Figure({ label, hint, value, sub }: { label: string; hint: string; value: string; sub?: string }) {
  return (
    <div className="min-w-0 border-l border-line px-[18px] py-3.5 first:border-l-0 max-md:[&:nth-child(3)]:border-l-0">
      <div className="text-xs text-faint"><Hint hint={hint}>{label}</Hint></div>
      <div className="mt-1 font-display text-[30px] leading-none text-fg tabular-nums">{value}</div>
      {sub && <div className="mt-1.5 text-xs text-faint">{sub}</div>}
    </div>
  );
}

/** This week in four figures, each experiment counted by the runs that finished it. */
export default function Stats({ stats }: { stats: WeekStats }) {
  const rate = stats.doneRate == null ? '–' : `${Math.round(stats.doneRate * 100)}%`;
  const ended = stats.doneRate == null ? undefined : `${stats.done} of ${Math.round(stats.done / stats.doneRate)}`;
  return (
    <section aria-label="This week" className="grid grid-cols-2 rounded-lg border border-line bg-surface shadow-panel md:grid-cols-4">
      <Figure label="This week" hint="Experiments, and runs outside one, started in the last 7 days" value={String(stats.items)} />
      <Figure label="Done" hint="Reached the end of the day, counted by the run that finished it (a fork, when one did)" value={rate} sub={ended} />
      <Figure label="Failed" hint="Ended early with an error. Listed under Needs attention." value={String(stats.failed)} />
      <Figure label="Running" hint="Running or queued now" value={String(stats.running)} />
    </section>
  );
}
