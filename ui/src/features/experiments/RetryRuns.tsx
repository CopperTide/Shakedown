// Retry the runs the platform failed (a provider error, a lost sandbox): each again from its start,
// as an unchanged rerun that counts in this experiment in place of the failure.
import { RotateCcw } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { retryAll, retryable } from '@/features/run/retry';
import type { Experiment } from '@/model/experiment';
import { rowsOf } from './summary';

/** The first branch of each run whose result the platform failed. */
export const retryIds = (e: Experiment): string[] =>
  rowsOf(e).flatMap((r) => (retryable(r.status) && r.branch_id ? [r.branch_id] : []));

export default function RetryRuns({ e, onRetried }: { e: Experiment; onRetried: () => void }) {
  const [busy, setBusy] = useState(false);
  const ids = retryIds(e);
  if (!ids.length) return null;
  const go = async () => {
    setBusy(true);
    const { started, error } = await retryAll(ids);
    if (error) toast.error(`${started} of ${ids.length} retried: ${error}`);
    setBusy(false);
    onRetried();
  };
  const what = ids.length === 1 ? 'the run' : `the ${ids.length} runs`;
  return <Button onClick={() => void go()} disabled={busy} title={`Run ${what} the platform failed again from the start`}><RotateCcw />Retry {ids.length === 1 ? 'run' : `${ids.length} runs`}</Button>;
}
