// Stop a running experiment: asks first; the runs that ended stay scored.
import { CircleStop } from 'lucide-react';
import { useState } from 'react';
import { stopExperiment } from '@/api/experiments';
import { Button } from '@/components/ui/button';
import { Dialog, DialogActions, DialogContent } from '@/components/ui/dialog';
import { useAction } from '@/hooks/useAction';

export default function StopButton({ id, onStopped }: { id: string; onStopped: () => void }) {
  const [open, setOpen] = useState(false);
  const { error, run } = useAction(async () => { await stopExperiment(id); onStopped(); });
  const stop = () => { setOpen(false); void run(); };
  return (
    <>
      <Button variant="ghost" onClick={() => setOpen(true)} title={error ?? undefined}><CircleStop />Stop</Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent title="Stop this experiment?" hint="Ended runs stay scored.">
          <DialogActions onCancel={() => setOpen(false)} onGo={stop} danger label="Stop" />
        </DialogContent>
      </Dialog>
    </>
  );
}
