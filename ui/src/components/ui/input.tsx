import type { ComponentProps, ReactNode } from 'react';
import { cn } from '@/lib/cn';
import { Hint } from './hint';

const control = 'h-9 w-full min-w-0 rounded-sm border border-line bg-raised px-3 text-sm max-sm:h-11 text-fg placeholder:text-faint disabled:opacity-50';

export function Input({ className, ...props }: ComponentProps<'input'>) {
  return <input className={cn(control, className)} {...props} />;
}

export function Textarea({ className, ...props }: ComponentProps<'textarea'>) {
  return <textarea className={cn(control, 'h-auto py-2 font-mono text-xs leading-5', className)} {...props} />;
}

/** The platform select, styled: right on every device, and keyboard-complete. */
export function NativeSelect({ className, ...props }: ComponentProps<'select'>) {
  return <select className={cn(control, 'pr-6', className)} {...props} />;
}

export function Checkbox({ className, ...props }: Omit<ComponentProps<'input'>, 'type'>) {
  return <input type="checkbox" className={cn('size-3.5 shrink-0 accent-[var(--accent)]', className)} {...props} />;
}

/** A label above its control; the hint shows on hovering the label. */
export function Field({ label, hint, className, children }: { label: ReactNode; hint?: ReactNode; className?: string; children: ReactNode }) {
  return (
    <label className={cn('flex min-w-0 flex-col gap-1', className)}>
      <span className="text-xs font-medium text-muted"><Hint hint={hint}>{label}</Hint></span>
      {children}
    </label>
  );
}
