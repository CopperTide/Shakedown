// A change to a file, line by line. The + and - stay, so the colour is never the only sign.
import { useMemo } from 'react';
import { CodeBlock } from '@/components/ui/code-block';
import { cn } from '@/lib/cn';
import { type DiffKind, diffLines } from './approvals';

const TONE: Record<DiffKind, string> = { add: 'bg-ok-soft text-fg', remove: 'bg-alarm-soft text-fg', hunk: 'text-faint', same: 'text-muted' };

export default function DiffView({ diff }: { diff: string }) {
  const lines = useMemo(() => diffLines(diff), [diff]);
  return (
    <CodeBlock tabIndex={0} aria-label="The change" className="max-h-72 p-0 py-1.5">
      <code className="block w-max min-w-full">
        {lines.map((l, i) => <span key={i} data-diff={l.kind} className={cn('block min-h-4 px-2', TONE[l.kind])}>{l.text}</span>)}
      </code>
    </CodeBlock>
  );
}
