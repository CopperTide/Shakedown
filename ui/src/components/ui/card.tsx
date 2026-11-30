import { type ReactNode, useId } from 'react';
import { cn } from '@/lib/cn';
import { Hint } from './hint';

/**
 * The one surface for panels: an optional header (title, a short data line, actions), a body and a
 * footer. `description` is data shown under the title ("2 scenarios"); `hint` is explanation, shown
 * only on hovering (or tapping) the title.
 */
export function Card({ title, description, hint, actions, footer, children, className }: {
  title?: ReactNode;
  description?: ReactNode;
  hint?: ReactNode;
  actions?: ReactNode;
  footer?: ReactNode;
  children?: ReactNode;
  className?: string;
}) {
  return (
    <section className={cn('min-w-0 rounded-lg border border-line bg-surface shadow-panel', className)}>
      {(title || actions) && (
        <header className="flex items-start gap-4 border-b border-line px-4 py-3">
          <div className="min-w-0 flex-1">
            {title && <h3 className="text-sm font-semibold text-fg"><Hint hint={hint}>{title}</Hint></h3>}
            {description && <p className="mt-1 text-xs text-muted">{description}</p>}
          </div>
          {actions}
        </header>
      )}
      {children}
      {footer && <footer className="flex items-center gap-2 rounded-b-lg border-t border-line bg-sunken px-4 py-2 text-xs text-muted">{footer}</footer>}
    </section>
  );
}

/**
 * A section of a page: a heading (explanation on hover via `hint`), an optional data line and
 * actions, then its content, with no border. Cards are only for separate things you open
 * (ui/DESIGN.md); a section is a heading and a divider.
 */
export function Section({ title, description, hint, actions, children, className }: {
  title: ReactNode;
  description?: ReactNode;
  hint?: ReactNode;
  actions?: ReactNode;
  children?: ReactNode;
  className?: string;
}) {
  const id = useId();
  return (
    <section aria-labelledby={id} className={cn('min-w-0', className)}>
      <header className="mb-2 flex flex-wrap items-baseline gap-x-2 gap-y-1">
        <h2 id={id} className="text-label font-semibold text-fg"><Hint hint={hint}>{title}</Hint></h2>
        {description && <span className="text-xs text-muted">{description}</span>}
        {actions && <div className="ml-auto flex flex-wrap items-center gap-2">{actions}</div>}
      </header>
      {children}
    </section>
  );
}
