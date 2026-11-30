import type { ComponentProps, ReactNode } from 'react';
import { cn } from '@/lib/cn';

/** A surface on the grey canvas: everything on a page sits in one. */
export function Panel({ className, ...props }: ComponentProps<'section'>) {
  return <section className={cn('min-w-0 rounded-lg border border-line bg-surface shadow-panel', className)} {...props} />;
}

/** A panel's title row: the title, an optional count or note, and actions on the right. */
export function PanelHeader({ title, meta, children, className }: { title: ReactNode; meta?: ReactNode; children?: ReactNode; className?: string }) {
  return (
    <header className={cn('flex min-h-10 flex-wrap items-center gap-x-3 gap-y-1 border-b border-line px-4 py-2', className)}>
      <h2 className="text-label font-semibold text-fg">{title}</h2>
      {meta != null && <span className="text-xs text-faint">{meta}</span>}
      {children && <div className="ml-auto flex flex-wrap items-center gap-2">{children}</div>}
    </header>
  );
}
