// The model's reasoning: folded, with a live mark while it grows.
import { Brain } from 'lucide-react';
import { memo } from 'react';
import Markdown from '@/components/Markdown';
import { cn } from '@/lib/cn';
import type { ThinkingItem } from '@/model/assistant';
import { Disclosure, useOpened } from './disclosure';

export default memo(function Thinking({ item, live }: { item: ThinkingItem; live: boolean }) {
  const [open, toggle] = useOpened(item.id);
  if (!item.text && !live) return null;
  return (
    <div className="min-w-0">
      <Disclosure open={open} onToggle={toggle} title={live ? 'Thinking…' : 'Thought about it'}
        icon={<Brain aria-hidden="true" className={cn('size-3.5 shrink-0', live ? 'text-copper motion-safe:animate-pulse' : 'text-faint')} />} />
      {open && <Markdown text={item.text} appLinks className="my-1 ml-1.5 border-l border-line pl-3.5 text-xs text-muted" />}
    </div>
  );
});
