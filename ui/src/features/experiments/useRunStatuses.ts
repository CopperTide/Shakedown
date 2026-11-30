// Each experiment file's status: its newest deployment's, in the one vocabulary; null when it
// was never deployed. Read again while one goes on.
import { experimentRuns } from '@/api/project';
import { pollWhile, useQuery } from '@/hooks/useQuery';
import { type Said, goesOn } from '@/lib/status';
import { summaryOf } from './summary';

const POLL_MS = 5000;

type Statuses = Record<string, Said | null>;

/** Each file's status; one that can't be read is left out. */
async function load(ids: string[]): Promise<Statuses> {
  const said = (id: string) => experimentRuns(id).then((r) => [id, r.deployments[0] ? summaryOf(r.deployments[0]).said : null] as const, () => null);
  const got = await Promise.all(ids.map(said));
  return Object.fromEntries(got.filter((g) => g !== null));
}

const anyGoesOn = (s: Statuses) => Object.values(s).some((x) => !!x && goesOn(x.status));

/** The status of each of `ids` by id; empty until read. */
export function useRunStatuses(ids: string[]): Statuses {
  const key = ids.length ? `experiment-status:${[...ids].sort().join(',')}` : null;
  return useQuery(key, () => load(ids), pollWhile(POLL_MS, anyGoesOn)).data ?? {};
}
