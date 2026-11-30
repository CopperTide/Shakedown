// A run's or an experiment's state on any page, in the one vocabulary (`lib/status.ts`): the word,
// its short reason, the numbers beside it, and whether a world was restored approximately.
import { Fragment } from 'react';
import { Hint } from '@/components/ui/hint';
import { StatusMark, Tag } from '@/components/ui/status';
import { cn } from '@/lib/cn';
import { type Said, STATUS_MARK, saidOf } from '@/lib/status';
import { APPROXIMATE_LABEL, isApproximate, planLine } from '@/model/restore';
import type { RestoredPart } from '@/model/types';

/** A status as glyph and word (colour only when it failed), then its short reason; the full error on hover. */
export function SaidMark({ said, className }: { said: Said; className?: string }) {
  const m = STATUS_MARK[said.status];
  return (
    <span className={cn('inline-flex shrink-0 items-center gap-1.5', className)}>
      <StatusMark mark={m} className={cn(said.status === 'running' && '[&>span:first-child]:animate-pulse [&>span:first-child]:text-copper')} />
      {said.reason && <Hint hint={said.error ?? undefined} className={cn('text-xs whitespace-nowrap', m.abnormal ? 'text-alarm' : 'text-muted')}>{said.reason}</Hint>}
    </span>
  );
}

/** A branch's status in the one vocabulary: a run that failed its checks with no error is Done. */
export function StatusChip({ of }: { of: { status: string; error?: string | null } }) {
  return <SaidMark said={saidOf(of)} />;
}

/** "14/17 · $3.81 · 07:44": a summary's figures, each one's label on hover. */
export function Pieces({ pieces, className }: { pieces: { text: string; hint: string }[]; className?: string }) {
  if (!pieces.length) return null;
  return (
    <span className={cn('inline-flex min-w-0 flex-wrap items-center gap-x-1.5 text-xs text-muted tabular-nums', className)}>
      {pieces.map((p, i) => (
        <Fragment key={p.hint + p.text}>
          {i > 0 && <span aria-hidden="true" className="text-faint">·</span>}
          <Hint hint={p.hint}>{p.text}</Hint>
        </Fragment>
      ))}
    </span>
  );
}

/** "Approximate restore" on a branch (or compare side) some part of which was restored approximately. */
export function ApproximateMark({ of }: { of: { restored?: RestoredPart[] | null } }) {
  if (!isApproximate(of)) return null;
  return <Tag tone="warn" title={of.restored?.map(planLine).join('\n')}>{APPROXIMATE_LABEL}</Tag>;
}
