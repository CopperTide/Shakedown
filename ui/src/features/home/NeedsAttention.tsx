import { Link } from 'react-router-dom';
import { SaidMark } from '@/components/marks';
import { Section } from '@/components/ui/card';
import { EmptyState } from '@/components/ui/state';
import { when } from '@/lib/format';
import type { Item } from './home';

/** Experiments that failed or stopped, newest first: status, name and when, each a link to it. */
export default function NeedsAttention({ items }: { items: Item[] }) {
  return (
    <Section title="Needs attention" hint="Experiments that failed or stopped, newest first">
      {items.length === 0 ? (
        <EmptyState title="All clear" className="py-6" />
      ) : (
        <ul className="divide-y divide-line overflow-hidden rounded-lg border border-line bg-surface">
          {items.map((i) => (
            <li key={i.key}>
              <Link to={i.href} className="flex min-h-11 flex-wrap items-center gap-x-3 gap-y-1 px-4 py-3 hover:bg-hover">
                <span className="min-w-0 flex-1 truncate text-sm font-medium">{i.name}</span>
                <SaidMark said={i.said} />
                <span className="w-14 text-right text-xs text-muted tabular-nums">{when(i.at)}</span>
              </Link>
            </li>
          ))}
        </ul>
      )}
    </Section>
  );
}
