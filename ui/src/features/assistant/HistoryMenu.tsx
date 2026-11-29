// Earlier conversations: open one, or delete it after a second click.
import { History, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { listSessions } from '@/api/assistant';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { ErrorState, LoadingState } from '@/components/ui/state';
import { useAction } from '@/hooks/useAction';
import { useQuery } from '@/hooks/useQuery';
import { cn } from '@/lib/cn';
import { ago, formatTime } from '@/lib/time';
import type { SessionSummary } from '@/model/assistant';
import { assistant } from './AssistantStore';
import { NO_CAPTURE, SURFACE } from './surface';
import { useAssistant } from './useAssistant';

function ConfirmDelete({ s, onDone, onKeep }: { s: SessionSummary; onDone: () => void; onKeep: () => void }) {
  const { busy, error, run } = useAction(async () => { await assistant.remove(s.id); onDone(); });
  return (
    <div className="grid gap-2 rounded-sm bg-sunken px-2 py-1.5">
      <p className="text-xs break-words">Delete “{s.title}”? Can’t be undone.</p>
      {error && <p role="alert" className="text-xs break-words text-alarm">{error}</p>}
      <div className="flex gap-2">
        <Button size="sm" variant="danger" disabled={busy} onClick={() => { void run(); }}>Delete</Button>
        <Button size="sm" variant="ghost" autoFocus disabled={busy} onClick={onKeep}>Keep</Button>
      </div>
    </div>
  );
}

function Entry({ s, onOpen, onDelete }: { s: SessionSummary; onOpen: () => void; onDelete: () => void }) {
  const isOpen = useAssistant((a) => a.id === s.id);
  return (
    <div className={cn('flex items-center gap-1 rounded-sm hover:bg-hover', isOpen && 'bg-accent-soft')}>
      <button type="button" aria-current={isOpen || undefined} onClick={onOpen} className="flex min-w-0 flex-1 items-center gap-2 px-2 py-1.5 text-left">
        <span className="min-w-0 flex-1 truncate" title={s.title}>{s.title}</span>
        <span className="shrink-0 text-2xs text-faint" title={formatTime(s.updated_at)}>{ago(s.updated_at)}</span>
      </button>
      <Button variant="ghost" size="icon" className="size-7" aria-label={`Delete ${s.title}`} onClick={onDelete}><Trash2 /></Button>
    </div>
  );
}

function Sessions({ onClose }: { onClose: () => void }) {
  const { data, error, reload } = useQuery('assistant-sessions', listSessions);
  const [deleting, setDeleting] = useState<string | null>(null);
  if (error) return <ErrorState error={error} onRetry={reload} />;
  if (!data) return <LoadingState label="Loading…" rows={2} className="p-1" />;
  if (!data.length) return <p className="px-2 py-1.5 text-xs text-muted">No earlier chats</p>;
  return (
    <ul className="grid gap-0.5">
      {data.map((s) => (
        <li key={s.id}>
          {deleting === s.id
            ? <ConfirmDelete s={s} onKeep={() => setDeleting(null)} onDone={() => { setDeleting(null); reload(); }} />
            : <Entry s={s} onOpen={() => { assistant.start(s.id); onClose(); }} onDelete={() => setDeleting(s.id)} />}
        </li>
      ))}
    </ul>
  );
}

export default function HistoryMenu() {
  const [open, setOpen] = useState(false);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild><Button variant="ghost" size="icon" aria-label="History" title="History"><History /></Button></PopoverTrigger>
      <PopoverContent {...SURFACE} align="end" aria-label="Earlier chats" className={`${NO_CAPTURE} w-80 max-w-[calc(100vw-24px)]`}>
        <Sessions onClose={() => setOpen(false)} />
      </PopoverContent>
    </Popover>
  );
}
