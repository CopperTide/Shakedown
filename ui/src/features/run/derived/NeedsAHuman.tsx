// The moments a run needed a person, as one line above the timeline: a chip per moment that opens
// its step (the message itself shows on hovering the chip, and in full in the step panel).
import { UserRound } from 'lucide-react';
import type { Event } from '@/model/types';
import { needsAHuman } from './humans';

export default function NeedsAHuman({ events, onSelect }: { events: Event[]; onSelect: (seq: number) => void }) {
  const moments = needsAHuman(events);
  if (moments.length === 0) return null;
  return (
    <section aria-label="Needs a human" className="flex flex-wrap items-center gap-2 text-sm">
      <span className="inline-flex items-center gap-2 font-medium text-warn"><UserRound aria-hidden="true" className="size-4" />Needs a human · {moments.length}</span>
      {moments.map((m) => (
        <button key={m.seq} type="button" onClick={() => onSelect(m.seq)} title={m.text}
          className="inline-flex h-8 items-center gap-1 rounded-sm border border-line bg-raised px-2 text-xs text-muted hover:bg-hover hover:text-fg max-sm:h-11">
          {m.kind === 'approval' ? 'Approval' : 'Message'}{' '}<span className="font-mono text-faint">#{m.seq}</span>
        </button>
      ))}
    </section>
  );
}
