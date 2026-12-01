// How many experiments are running, for the sidebar's badge: read every 15 s while a page is open.
import { experiments } from '@/api/experiments';
import { pollWhile, useQuery } from '@/hooks/useQuery';

const POLL_MS = 15_000;

/** The running experiments' count; 0 until read or when it can't be. */
export function useRunningCount(): number {
  const q = useQuery('experiments-running', experiments, { ...pollWhile(POLL_MS, () => true), shared: true });
  return (q.data ?? []).filter((e) => e.status === 'running').length;
}
