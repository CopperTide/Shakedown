import type { ReactNode } from 'react';
import { Link } from 'react-router-dom';
import { cn } from '@/lib/cn';

/** A link to a page of the app; only the words when there is no page to go to. */
export function PageLink({ to, children, className }: { to: string | null; children: ReactNode; className?: string }) {
  if (!to) return <span className={className}>{children}</span>;
  return <Link to={to} className={cn('text-accent underline-offset-2 hover:underline', className)}>{children}</Link>;
}
