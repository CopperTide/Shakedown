import type { ComponentProps } from 'react';
import { cn } from '@/lib/cn';
import type { Mark } from '@/lib/mark';
import { MarkIcon } from './mark-icon';

/** Glyph + word, then colour: abnormal states get the alarm colour and a tinted chip. */
export function StatusMark({ mark, className, title }: { mark: Mark; className?: string; title?: string }) {
  return (
    <span
      title={title}
      className={cn(
        'inline-flex shrink-0 items-center gap-1 text-xs whitespace-nowrap',
        mark.abnormal ? 'font-medium text-alarm' : 'text-muted',
        className,
      )}
    >
      <MarkIcon glyph={mark.glyph} className="size-3.5" />
      {mark.word}
    </span>
  );
}

/** A neutral label: "simulated", "safety", a system kind. `tone="warn"` for a caution worth noticing. */
export function Tag({ className, tone, ...props }: ComponentProps<'span'> & { tone?: 'warn' | 'alarm' }) {
  return (
    <span
      className={cn(
        'inline-flex shrink-0 items-center gap-1 rounded-sm border px-1 text-xs leading-4 whitespace-nowrap',
        tone === 'warn' ? 'border-transparent bg-warn-soft text-warn' : tone === 'alarm' ? 'border-transparent bg-alarm-soft text-alarm' : 'border-line text-muted',
        className,
      )}
      {...props}
    />
  );
}
