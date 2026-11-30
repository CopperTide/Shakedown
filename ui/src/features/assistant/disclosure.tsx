// What the person opened in a conversation, kept while rows come, fold together and change.
import { ChevronRight } from 'lucide-react';
import { type ReactNode, createContext, useContext, useState } from 'react';
import { cn } from '@/lib/cn';

/** The ids of the opened items. One set per conversation. */
export const Opened = createContext<Set<number>>(new Set());

/** Whether item `id` is open. A group starts open when one of its `members` was. */
export function useOpened(id: number, members: number[] = []): [boolean, () => void] {
  const opened = useContext(Opened);
  const [open, setOpen] = useState(() => opened.has(id) || members.some((m) => opened.has(m)));
  const toggle = () => {
    if (open) [id, ...members].forEach((i) => opened.delete(i));
    else opened.add(id);
    setOpen(!open);
  };
  return [open, toggle];
}

/** A labelled part of an opened call: its input, result or error. */
export function Part({ label, children }: { label: string; children: ReactNode }) {
  return <section className="grid min-w-0 gap-1"><h4 className="text-2xs font-medium text-faint">{label}</h4>{children}</section>;
}

/** One quiet line that opens and closes what is under it. */
export function Disclosure({ open, onToggle, icon, title, meta, className }: {
  open: boolean; onToggle: () => void; icon?: ReactNode; title: ReactNode; meta?: ReactNode; className?: string;
}) {
  return (
    <button type="button" aria-expanded={open} onClick={onToggle}
      className={cn('group flex w-full min-w-0 items-center gap-2 rounded-md py-0.5 text-left text-xs text-muted hover:text-fg', className)}>
      {icon}
      <span className="min-w-0 flex-1 truncate" title={typeof title === 'string' ? title : undefined}>{title}</span>
      {meta && <span className="shrink-0 text-2xs text-faint tabular-nums">{meta}</span>}
      <ChevronRight aria-hidden="true" className={cn('size-3.5 shrink-0 text-faint motion-safe:transition-transform', open && 'rotate-90')} />
    </button>
  );
}
