// An experiment file's earlier deployments, folded: each a line (when, status, figures) to its page.
import { Link } from 'react-router-dom';
import { Pieces, SaidMark } from '@/components/marks';
import type { Experiment } from '@/model/experiment';
import { Fold } from './Fold';
import { piecesOf, summaryOf } from './summary';

export default function Earlier({ list }: { list: Experiment[] }) {
  if (!list.length) return null;
  return (
    <Fold title={`Earlier deployments (${list.length})`}>
      <ul className="divide-y divide-line">
        {list.map((e) => {
          const sm = summaryOf(e);
          return (
            <li key={e.id}>
              <Link to={`/experiments/${e.id}`} className="flex min-h-11 flex-wrap items-center gap-x-3 gap-y-1 py-2 hover:bg-hover">
                <SaidMark said={sm.said} />
                <Pieces pieces={piecesOf(sm, 'list')} />
              </Link>
            </li>
          );
        })}
      </ul>
    </Fold>
  );
}
