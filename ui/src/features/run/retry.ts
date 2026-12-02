// Retrying a run the platform failed (a provider error, a lost sandbox, shaked restarting): the
// run again from its start, as a rerun with no change. shaked counts an unchanged rerun as the
// run's result (`result_run.rs`), so the retry lands in the run's experiment in place of the failure.
import { branch, fork } from '@/api/branches';
import { asRecord } from '@/lib/record';
import type { Event, ForkResponse } from '@/model/types';

/** True for a status the platform caused, not the agents: what a retry is for. */
export const retryable = (status: string) => status === 'infra_error' || status === 'interrupted';

const setupFailed = (e: Event) => e.agent === 'setup' && asRecord(e.payload).error != null;

/** Where a retry forks: the run's start; null when its world never started or its setup failed,
 * which a fork can't make again. */
export function retryAt(events: Event[]): number | null {
  if (events.some(setupFailed)) return null;
  return events.find((e) => e.kind === 'run_start')?.seq ?? null;
}

/** Retries the branch from its run's start, reading its steps when they aren't given. */
export async function retry(branchId: string, events?: Event[]): Promise<ForkResponse> {
  const at = retryAt(events ?? (await branch(branchId, true)).events);
  if (at == null) throw new Error("The run was never set up: deploy the experiment again");
  return fork(branchId, { at_seq: at });
}

/** Retries each branch in turn: how many retries started, and the first error. */
export async function retryAll(branchIds: string[]): Promise<{ started: number; error: string | null }> {
  let started = 0;
  let error: string | null = null;
  for (const id of branchIds) {
    try {
      await retry(id);
      started += 1;
    } catch (e) {
      error ??= e instanceof Error ? e.message : String(e);
    }
  }
  return { started, error };
}
