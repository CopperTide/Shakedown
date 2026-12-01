// Experiments: one row per experiment, what still runs on top. A row is its newest deployment's
// status and figures, the whole row a link; repeats fold under it ("3 earlier"). Tick two or more
// and Compare. Filters: a search box and the status chips.
import { AlertTriangle, ChevronDown, ChevronRight, GitCompareArrows, Plus } from 'lucide-react';
import { useState } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import { experiments as listExperiments } from '@/api/experiments';
import { listItems } from '@/api/project';
import { Pieces, SaidMark } from '@/components/marks';
import { Button } from '@/components/ui/button';
import { Hint } from '@/components/ui/hint';
import { Checkbox, Input } from '@/components/ui/input';
import { PageBody, PageHeader } from '@/components/ui/page';
import { Segmented } from '@/components/ui/segmented';
import { EmptyState, ErrorState } from '@/components/ui/state';
import { useOnScreen } from '@/hooks/useOnScreen';
import { useProjectChanged } from '@/hooks/useProjectItems';
import { pollWhile, useQuery } from '@/hooks/useQuery';
import { type Status, goesOn } from '@/lib/status';
import type { Experiment } from '@/model/experiment';
import { type Group, groupsOf, searched } from './groups';
import { type Summary, piecesOf, summaryOf } from './summary';
import { useDetails } from './useDetails';

type Filter = 'all' | 'running' | Exclude<Status, 'running' | 'queued'>;
const FILTERS: { id: Filter; label: string }[] = [
  { id: 'all', label: 'All' }, { id: 'running', label: 'Running' }, { id: 'done', label: 'Done' }, { id: 'stopped', label: 'Stopped' }, { id: 'failed', label: 'Failed' },
];

/** Whether a row's status passes the filter (Running takes Queued too). */
const passes = (f: Filter, sm: Summary | null) =>
  f === 'all' || (sm != null && (f === 'running' ? goesOn(sm.said.status) : sm.said.status === f));

interface Row { g: Group; sm: Summary | null }

function Problems({ g }: { g: Group }) {
  const problems = g.file?.problems ?? [];
  if (!problems.length) return null;
  return <Hint hint={problems.map((p) => p.message).join('\n')} className="shrink-0 text-warn"><AlertTriangle className="size-3.5" aria-label={`${problems.length} problems`} /></Hint>;
}

/** Earlier deployments of a row, read when unfolded: when, status and figures, each to its page. */
function EarlierRows({ list }: { list: Experiment[] | { id: string }[] }) {
  const details = useDetails(list.map((e) => e.id));
  return (
    <ul className="pb-1">
      {list.map(({ id }) => {
        const d = details[id];
        const sm = d ? summaryOf(d) : null;
        return (
          <li key={id}>
            <Link to={`/experiments/${id}`} className="flex flex-wrap items-center gap-x-3 gap-y-1 py-2 pr-4 pl-10 hover:bg-hover">
              {sm ? <><SaidMark said={sm.said} /><Pieces pieces={piecesOf(sm, 'list')} /></> : <span className="text-xs text-faint">…</span>}
            </Link>
          </li>
        );
      })}
    </ul>
  );
}

/** One experiment: tick, name, status and figures, the whole row its link; then its earlier attempts, folded. */
function GroupRow({ row: { g, sm }, ticked, onTick }: { row: Row; ticked: boolean; onTick: (on: boolean) => void }) {
  const [open, setOpen] = useState(false);
  const live = !!sm && goesOn(sm.said.status);
  return (
    <li>
      <div className="flex items-center gap-3 pl-4 hover:bg-hover">
        {live || !g.latest
          ? <span className="w-3.5 shrink-0" />
          : <Checkbox aria-label={`Tick ${g.label}`} checked={ticked} onChange={(e) => onTick(e.target.checked)} />}
        <Link to={g.href} className="flex min-h-11 min-w-0 flex-1 flex-col justify-center gap-1 py-3 pr-3 sm:flex-row sm:items-center sm:gap-4">
          <span className="flex min-w-0 items-center gap-2 sm:w-2/5 sm:shrink-0"><span className="truncate text-sm font-medium">{g.label}</span><Problems g={g} /></span>
          <span className="flex min-w-0 flex-1 flex-wrap items-center gap-x-3 gap-y-1">
            {sm ? <><SaidMark said={sm.said} /><Pieces pieces={piecesOf(sm, 'list')} /></> : <span className="text-xs text-faint">{g.latest ? '…' : 'Not run'}</span>}
          </span>
          <ChevronRight className="hidden size-4 shrink-0 text-faint sm:block" aria-hidden="true" />
        </Link>
      </div>
      {g.earlier.length > 0 && (
        <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="ml-10 flex items-center gap-1 pb-2 text-xs text-muted hover:text-fg">
          {g.earlier.length} earlier{open ? <ChevronDown aria-hidden="true" className="size-3" /> : <ChevronRight aria-hidden="true" className="size-3" />}
        </button>
      )}
      {open && <EarlierRows list={g.earlier} />}
    </li>
  );
}

function Rows({ rows, ticked, tick }: { rows: Row[]; ticked: Set<string>; tick: (key: string, on: boolean) => void }) {
  return <ul className="divide-y divide-line">{rows.map((r) => <GroupRow key={r.g.key} row={r} ticked={ticked.has(r.g.key)} onTick={(on) => tick(r.g.key, on)} />)}</ul>;
}

/** The experiment files and the deployments made, as groups, with each newest deployment's summary. */
function useRows() {
  const files = useQuery('experiment-files', () => listItems('experiments').then((r) => r.items));
  const listed = useQuery('experiments-listed', listExperiments, pollWhile(10_000, (l) => l.some((e) => e.status === 'running')));
  const groups = groupsOf(files.data ?? [], listed.data ?? []);
  const details = useDetails(groups.flatMap((g) => (g.latest ? [g.latest.id] : [])));
  const rows: Row[] = groups.map((g) => {
    const d = g.latest && details[g.latest.id];
    return { g, sm: d ? summaryOf(d) : null };
  });
  const loaded = files.data != null && listed.data != null;
  return { rows, loaded, error: files.error ?? listed.error, reload: () => { files.reload(); listed.reload(); } };
}

/** Compare (once two are ticked) and New. */
function Actions({ compare, newButton }: { compare: string[]; newButton: React.ReactNode }) {
  const navigate = useNavigate();
  return (
    <>
      <Button disabled={compare.length < 2} onClick={() => navigate(`/experiments/compare?ids=${compare.join(',')}`)} title="Tick two or more"><GitCompareArrows />Compare{compare.length > 1 ? ` ${compare.length}` : ''}</Button>
      {newButton}
    </>
  );
}

/** The ticked rows' keys, and ticking. */
function useTicks() {
  const [ticked, setTicked] = useState<Set<string>>(new Set());
  const tick = (key: string, on: boolean) => setTicked((t) => { const n = new Set(t); if (on) n.add(key); else n.delete(key); return n; });
  return { ticked, tick };
}

export default function ExperimentsListPage() {
  const { rows, loaded, error, reload } = useRows();
  const [query, setQuery] = useState('');
  const [filter, setFilter] = useState<Filter>('all');
  const { ticked, tick } = useTicks();
  const shown = rows.filter((r) => searched([r.g], query).length > 0 && passes(filter, r.sm));
  const running = shown.filter((r) => r.sm && goesOn(r.sm.said.status));
  const rest = shown.filter((r) => !running.includes(r));
  const compare = rows.filter((r) => ticked.has(r.g.key) && r.g.latest).map((r) => r.g.latest!.id);
  useOnScreen('Search', query.trim());
  useOnScreen('Status filter', filter !== 'all' && FILTERS.find((f) => f.id === filter)?.label);
  useProjectChanged(reload);
  const newButton = <Button variant="primary" asChild><Link to="/experiments/new"><Plus />New experiment</Link></Button>;
  return (
    <>
      <PageHeader title={<Hint hint="Each experiment runs one scenario against the agent setups you compare.">Experiments</Hint>} actions={<Actions compare={compare} newButton={newButton} />} width="default" />
      <PageBody width="default">
        {error && <ErrorState error={String(error)} onRetry={reload} />}
        {loaded && rows.length === 0 ? <EmptyState title="No experiments yet" action={newButton} /> : (
          <>
            <div className="flex flex-wrap items-center gap-3">
              <Input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Search" className="max-w-56" aria-label="Search" />
              <Segmented label="Status" value={filter} options={FILTERS} onChange={setFilter} className="max-w-full overflow-x-auto" />
            </div>
            <div className="overflow-hidden rounded-lg border border-line bg-surface">
              {running.length > 0 && (
                <section aria-label="Running" className="border-b border-line">
                  <h2 className="px-4 pt-3 text-label font-semibold text-muted">Running</h2>
                  <Rows rows={running} ticked={ticked} tick={tick} />
                </section>
              )}
              <Rows rows={rest} ticked={ticked} tick={tick} />
              {loaded && shown.length === 0 && <p className="px-4 py-6 text-center text-sm text-muted">None</p>}
            </div>
          </>
        )}
      </PageBody>
    </>
  );
}
