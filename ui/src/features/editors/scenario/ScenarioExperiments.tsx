// Every experiment that plays the scenario, each a link: sub-experiments under their parent, and
// whether each has run.
import { CornerDownRight } from 'lucide-react';
import { Link } from 'react-router-dom';
import { Section } from '@/components/ui/card';
import { SaidMark } from '@/components/marks';
import { ordered, rowOf } from '@/features/experiments/list';
import { useRunStatuses } from '@/features/experiments/useRunStatuses';
import type { ItemSummary } from '@/model/project';

export default function ScenarioExperiments({ experiments }: { experiments: ItemSummary[] }) {
  const statuses = useRunStatuses(experiments.map((e) => e.id));
  const rows = ordered(experiments.map(rowOf));
  const n = rows.length;
  return (
    <Section title="Experiments" description={n ? `${n} experiment${n === 1 ? '' : 's'}` : undefined}>
      {n === 0
        ? <p className="text-sm text-muted">No experiments yet.</p>
        : (
          <ul className="divide-y divide-line overflow-hidden rounded-lg border border-line bg-surface">
            {rows.map((r) => (
              <li key={r.id}>
                <Link to={`/experiments/file/${r.id}`} className="flex items-center gap-3 px-4 py-3 text-sm transition-colors hover:bg-hover">
                  <span className="flex min-w-0 flex-1 items-center font-medium" style={{ paddingLeft: r.depth * 20 }}>
                    {r.depth > 0 && <CornerDownRight className="mr-2 size-3.5 shrink-0 text-faint" aria-hidden="true" />}
                    <span className="truncate">{r.label}</span>
                  </span>
                  {statuses[r.id] ? <SaidMark said={statuses[r.id]!} /> : statuses[r.id] === null && <span className="text-xs text-faint">Not run</span>}
                  <span className="w-16 text-right text-xs text-faint tabular-nums">{r.setups} setup{r.setups === 1 ? '' : 's'}</span>
                </Link>
              </li>
            ))}
          </ul>
        )}
    </Section>
  );
}
