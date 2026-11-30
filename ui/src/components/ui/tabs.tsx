import * as TabsPrimitive from '@radix-ui/react-tabs';
import type { ComponentProps, ReactNode } from 'react';
import { Link } from 'react-router-dom';
import { cn } from '@/lib/cn';

export const Tabs = TabsPrimitive.Root;

export function TabsList({ className, ...props }: ComponentProps<typeof TabsPrimitive.List>) {
  return <TabsPrimitive.List className={cn('scroll-quiet flex items-center gap-4 shadow-[inset_0_-1px_0_var(--line)]', className)} {...props} />;
}

export function TabsTrigger({ className, ...props }: ComponentProps<typeof TabsPrimitive.Trigger>) {
  return (
    <TabsPrimitive.Trigger
      className={cn(
        'shrink-0 border-b-2 border-transparent py-2 text-sm font-medium whitespace-nowrap text-muted hover:text-fg data-[state=active]:border-accent data-[state=active]:text-fg max-sm:py-3',
        className,
      )}
      {...props}
    />
  );
}

export function TabsContent({ className, ...props }: ComponentProps<typeof TabsPrimitive.Content>) {
  return <TabsPrimitive.Content className={cn('min-h-0 outline-none', className)} {...props} />;
}

/** Views that are pages of their own (Watch, Timeline, Compare): tabs drawn like `TabsList`, each a link. */
export function TabLinks({ className, label, children }: { className?: string; label: string; children: ReactNode }) {
  return <nav aria-label={label} className={cn('scroll-quiet flex items-center gap-4 shadow-[inset_0_-1px_0_var(--line)]', className)}>{children}</nav>;
}

/** One view of `TabLinks`; `active` draws the copper underline, `disabled` a faint tab that opens nothing. */
export function TabLink({ active, disabled, className, ...props }: ComponentProps<typeof Link> & { active: boolean; disabled?: boolean }) {
  const base = 'shrink-0 border-b-2 py-2 text-sm font-medium whitespace-nowrap max-sm:py-3';
  if (disabled) return <span aria-disabled="true" className={cn(base, 'cursor-default border-transparent text-faint', className)}>{props.children as ReactNode}</span>;
  return (
    <Link aria-current={active ? 'page' : undefined}
      className={cn(base, active ? 'border-accent text-fg' : 'border-transparent text-muted hover:text-fg', className)}
      {...props} />
  );
}
