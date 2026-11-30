// An experiment file's earlier deployments, folded: each a line (when, status, figures) to its page.
import { Link } from 'react-router-dom';
import { Pieces, SaidMark } from '@/components/marks';
import type { Experiment } from '@/model/experiment';
import { piecesOf, summaryOf } from './summary';

export default function Earlier({ list }: { list: Experiment[] }) {
  if (!list.length) return null;
  return (
    <details className="rounded-lg border border-line bg-surface">
      <summary className="cursor-pointer px-4 py-2.5 text-sm text-muted hover:text-fg">{list.length} earlier</summary>
      <ul className="divide-y divide-line border-t border-line">
        {list.map((e) => {
          const sm = summaryOf(e);
          return (
            <li key={e.id}>
              <Link to={`/experiments/${e.id}`} className="flex flex-wrap items-center gap-x-3 gap-y-1 px-4 py-2 hover:bg-hover">
                <SaidMark said={sm.said} />
                <Pieces pieces={piecesOf(sm, 'list')} />
              </Link>
            </li>
          );
        })}
      </ul>
    </details>
  );
}
