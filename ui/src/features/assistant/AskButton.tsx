// The top bar's button that opens and closes the assistant. While the panel is closed it says when
// an answer is being worked on, and when a decision is needed.
import { Sparkles } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Tag } from '@/components/ui/status';
import { cn } from '@/lib/cn';
import { waitingIn } from './events';
import { togglePanel, usePanelOpen } from './panelState';
import { SURFACE } from './surface';
import { useAssistant, useBusy } from './useAssistant';

export default function AskButton() {
  const open = usePanelOpen();
  const busy = useBusy();
  const needsYou = useAssistant((s) => waitingIn(s) !== null || s.away.some((a) => a.waiting)) && !open;
  return (
    <Button {...SURFACE} onClick={togglePanel} aria-expanded={open} title={needsYou ? 'The assistant needs your decision (⌘J)' : 'Ask the assistant (⌘J)'}>
      <Sparkles className={cn('text-copper', busy && !open && 'motion-safe:animate-pulse')} />Ask
      {needsYou && <Tag tone="warn">Needs you</Tag>}
    </Button>
  );
}
