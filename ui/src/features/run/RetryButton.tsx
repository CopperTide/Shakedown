// Retry: on a run the platform failed, the run again from its start, in the same experiment.
import { RotateCcw } from 'lucide-react';
import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { errorMessage } from '@/lib/errors';
import { path } from '@/lib/url';
import type { BranchDetail } from '@/model/types';
import { forkNotice } from './forkNotice';
import { retry, retryAt, retryable } from './retry';

export default function RetryButton({ runId, d }: { runId: string; d: BranchDetail }) {
  const nav = useNavigate();
  const [busy, setBusy] = useState(false);
  if (!retryable(d.status) || retryAt(d.events) == null) return null;
  const go = async () => {
    setBusy(true);
    try {
      const r = await retry(d.id, d.events);
      nav(path`/runs/${runId}/${r.branch_id}`, { state: { notice: r.driver ? forkNotice(r) : null } });
    } catch (e) {
      toast.error(`Retry failed: ${errorMessage(e)}`);
      setBusy(false);
    }
  };
  return <Button onClick={() => void go()} disabled={busy} title="Run it again from the start"><RotateCcw />Retry</Button>;
}
