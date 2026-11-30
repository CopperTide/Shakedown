// The conversation, scrolling. Only rows whose items changed are drawn again.
import { ArrowDown } from 'lucide-react';
import { type MouseEvent, memo, useMemo, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { LoadingState } from '@/components/ui/state';
import type { Item, ToolItem } from '@/model/assistant';
import { DELEGATE, delegationOf, news } from './delegation';
import { Opened } from './disclosure';
import { waitingIn } from './events';
import ItemView, { Question } from './ItemView';
import PanelBoundary from './PanelBoundary';
import { type Row, rowsOf, sameRow } from './rows';
import ToolGroup from './ToolGroup';
import { toolTitle } from './toolTitles';
import { useAssistant, useBusy } from './useAssistant';
import { useFollow } from './useFollow';
import Welcome from './Welcome';

const brokenRow = () => <p className="text-xs text-faint">This part couldn’t be shown.</p>;

const RowView = memo(
  ({ row, live }: { row: Row; live: boolean }) => (
    <PanelBoundary fallback={brokenRow}>{'item' in row ? <ItemView item={row.item} live={live} /> : <ToolGroup items={row.group} />}</PanelBoundary>
  ),
  (a, b) => a.live === b.live && sameRow(a.row, b.row),
);
RowView.displayName = 'RowView';

/** Says at once, and for as long as it lasts, that an answer is being worked on. */
function Working() {
  const busy = useBusy();
  const stopping = useAssistant((s) => s.stopping);
  const waiting = useAssistant(waitingIn);
  if (!busy || (waiting && !stopping)) return null;
  return (
    <p className="flex items-center gap-2 text-xs text-faint">
      <span aria-hidden="true" className="size-1.5 rounded-full bg-copper motion-safe:animate-pulse" />{stopping ? 'Stopping…' : 'Working…'}
    </p>
  );
}

/** Tells a screen reader what happens, instead of reading the answer out word by word. */
function Announcer() {
  const busy = useBusy();
  const waiting = useAssistant(waitingIn);
  const worked = useRef(false);
  if (busy) worked.current = true;
  const said = waiting ? `Needs your decision: ${toolTitle(waiting)}` : busy ? 'Working on an answer' : worked.current ? 'The answer has ended' : '';
  return <p role="status" className="sr-only">{said}</p>;
}

const isDelegation = (i: Item): i is ToolItem => i.kind === 'tool' && i.name === DELEGATE;

/** What a screen reader was told: each call's subagent states, by the call's id in one conversation. */
interface Told { chat: string | null; states: Map<number, string[]>; said: string }

/**
 * Tells a screen reader when a subagent starts or ends, never each of its steps. Subagents that
 * ended before the page saw them, as in a conversation opened later, are not told.
 */
function SubagentNews() {
  const chat = useAssistant((s) => s.id);
  const calls = useAssistant((s) => s.items).filter(isDelegation);
  const [told, setTold] = useState<Told>({ chat, states: new Map(), said: '' });
  const now = calls.map((c) => ({ call: c, subagents: delegationOf(c).subagents }));
  const known = told.chat === chat ? told.states : new Map<number, string[]>();
  const changed = told.chat !== chat || now.some(({ call, subagents }) => subagents.map((s) => s.state).join() !== known.get(call.id)?.join());
  if (changed) {
    const said = now.map(({ call, subagents }) => {
      const before = known.get(call.id) ?? (call.state === 'running' ? [] : null);
      return before ? news(before, subagents) : '';
    }).filter(Boolean).join(' ');
    setTold({ chat, states: new Map(now.map(({ call, subagents }) => [call.id, subagents.map((s) => s.state)])), said: said || (told.chat === chat ? told.said : '') });
  }
  return <p role="status" className="sr-only">{told.said}</p>;
}

function Rows() {
  const items = useAssistant((s) => s.items);
  const running = useAssistant((s) => s.running);
  const rows = useMemo(() => rowsOf(items), [items]);
  return rows.map((row, i) => <RowView key={row.key} row={row} live={running && i === rows.length - 1} />);
}

export default function MessageLog() {
  const sending = useAssistant((s) => s.sending);
  const loading = useAssistant((s) => s.loading);
  const isEmpty = useAssistant((s) => !s.items.length);
  const waiting = useAssistant(waitingIn);
  const opened = useRef(new Set<number>());
  const { boxRef, contentRef, away, jump, onScroll, hold } = useFollow(waiting?.id ?? null, sending?.text);
  const onClick = (e: MouseEvent) => { if ((e.target as Element).closest('[aria-expanded]')) hold(); };
  return (
    <div className="relative min-h-0 flex-1">
      <div ref={boxRef} role="log" aria-live="off" aria-label="Conversation" tabIndex={0} onScroll={onScroll} onClickCapture={onClick}
        className="h-full overflow-x-hidden overflow-y-auto overscroll-contain px-4 py-4 -outline-offset-2">
        <div ref={contentRef} className="flex min-h-full min-w-0 flex-col gap-2.5 [&>*]:min-w-0 [&>*]:shrink-0">
          <Opened.Provider value={opened.current}>
            {loading && <LoadingState label="Loading the conversation…" className="p-0" />}
            {!loading && isEmpty && !sending && <Welcome />}
            <Rows />
            {sending && <Question text={sending.text} seeing={null} />}
            <Working />
          </Opened.Provider>
        </div>
      </div>
      {away && (
        <Button size="sm" className="absolute bottom-3 left-1/2 -translate-x-1/2 rounded-full shadow-pop" onClick={jump}>
          <ArrowDown />{waiting ? 'See what needs your decision' : 'Jump to latest'}
        </Button>
      )}
      <Announcer />
      <SubagentNews />
    </div>
  );
}
