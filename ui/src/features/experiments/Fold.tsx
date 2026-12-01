// The folded parts of an experiment page: plain disclosure rows with dividers, no cards
// ("14 passed checks ›", "Earlier deployments (2) ›", "Configuration ›").
import { ChevronRight } from 'lucide-react';
import type { ReactNode } from 'react';

/** The folds of a page, one under another, divided by lines. */
export function Folds({ children }: { children: ReactNode }) {
  return <div className="flex flex-col border-t border-line">{children}</div>;
}

/** One disclosure row: its title and a chevron that turns when open, then its content. */
export function Fold({ title, children, onToggle }: { title: ReactNode; children: ReactNode; onToggle?: (open: boolean) => void }) {
  return (
    <details onToggle={onToggle && ((e) => onToggle(e.currentTarget.open))} className="group border-b border-line">
      <summary className="flex min-h-11 cursor-pointer list-none items-center gap-2 py-3 text-sm hover:text-fg [&::-webkit-details-marker]:hidden">
        <span className="min-w-0 flex-1">{title}</span>
        <ChevronRight aria-hidden="true" className="size-4 shrink-0 text-faint transition-transform group-open:rotate-90" />
      </summary>
      <div className="pb-4">{children}</div>
    </details>
  );
}
