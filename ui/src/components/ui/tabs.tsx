import * as TabsPrimitive from '@radix-ui/react-tabs';
import type { ComponentProps, ReactNode } from 'react';
import { Link } from 'react-router-dom';
import { cn } from '@/lib/cn';

export const Tabs = TabsPrimitive.Root;

export function TabsList({ className, ...props }: ComponentProps<typeof TabsPrimitive.List>) {
  return <TabsPrimitive.List className={cn('flex items-center gap-4 overflow-x-auto border-b border-line', className)} {...props} />;
}

export function TabsTrigger({ className, ...props }: ComponentProps<typeof TabsPrimitive.Trigger>) {
  return (
    <TabsPrimitive.Trigger
      className={cn(
        '-mb-px shrink-0 border-b-2 border-transparent py-2 text-sm font-medium whitespace-nowrap text-muted hover:text-fg data-[state=active]:border-accent data-[state=active]:text-fg max-sm:py-3',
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
  return <nav aria-label={label} className={cn('flex items-center gap-4 overflow-x-auto border-b border-line', className)}>{children}</nav>;
}

/** One view of `TabLinks`; `active` draws the copper underline. */
export function TabLink({ active, className, ...props }: ComponentProps<typeof Link> & { active: boolean }) {
  return (
    <Link aria-current={active ? 'page' : undefined}
      className={cn('-mb-px shrink-0 border-b-2 py-2 text-sm font-medium whitespace-nowrap max-sm:py-3', active ? 'border-accent text-fg' : 'border-transparent text-muted hover:text-fg', className)}
      {...props} />
  );
}
