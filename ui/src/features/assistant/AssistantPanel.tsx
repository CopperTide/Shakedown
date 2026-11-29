// The panel's content: its header, the conversation and the composer. Loaded when it first opens.
import { Sparkles, SquarePen, X } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Hint } from '@/components/ui/hint';
import { assistant } from './AssistantStore';
import Composer from './Composer';
import HistoryMenu from './HistoryMenu';
import MessageLog from './MessageLog';
import { setPanelOpen } from './panelState';
import { useAssistant } from './useAssistant';
import { useStatus } from './useStatus';
import { NotReady } from './Welcome';

/** What the assistant may do on its own, on hovering its name. */
const POLICY = 'Reads run right away. It asks before it changes files, starts runs, spends money or deletes.';

function Header() {
  const title = useAssistant((s) => (s.items.length ? s.title : ''));
  return (
    <header className="flex h-12 shrink-0 items-center gap-1 border-b border-line pr-2 pl-4">
      <Sparkles aria-hidden="true" className="mr-1.5 size-4 shrink-0 text-copper" />
      <h2 className="min-w-0 flex-1 truncate text-sm font-semibold" title={title || undefined}><Hint hint={POLICY}>{title || 'Assistant'}</Hint></h2>
      <Button variant="ghost" size="icon" aria-label="New chat" title="New chat" onClick={() => assistant.start(null)}><SquarePen /></Button>
      <HistoryMenu />
      <Button variant="ghost" size="icon" aria-label="Close" title="Close (⌘J)" onClick={() => setPanelOpen(false)}><X /></Button>
    </header>
  );
}

/** Other chats that still work on an answer: one may need a decision. */
function Away() {
  const away = useAssistant((s) => s.away);
  return away.map((a) => (
    <button key={a.id} type="button" onClick={() => assistant.start(a.id)}
      className={`flex shrink-0 items-center gap-2 border-b border-line px-4 py-1.5 text-left text-xs ${a.waiting ? 'bg-warn-soft text-warn' : 'bg-sunken text-muted'} hover:text-fg`}>
      <span className="min-w-0 flex-1 truncate">{a.waiting ? 'Needs your decision' : 'Still working'}: {a.title}</span><span className="shrink-0 font-medium">Open</span>
    </button>
  ));
}

/** Above the composer of a conversation that can't go on for now. */
function Unavailable() {
  const { data } = useStatus();
  const hasItems = useAssistant((s) => s.items.length > 0);
  return data?.ready === false && hasItems ? <div className="px-3 pb-3"><NotReady {...data} /></div> : null;
}

export default function AssistantPanel() {
  const opened = useAssistant((s) => s.opened);
  return (
    <>
      <Header />
      <Away />
      <MessageLog key={opened} />
      <Unavailable />
      <Composer />
    </>
  );
}
