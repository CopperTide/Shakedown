// The details of the experiments named, by id, read again while any of them runs.
import { experiment } from '@/api/experiments';
import { pollWhile, useQuery } from '@/hooks/useQuery';
import { goesOn } from '@/lib/status';
import type { Experiment } from '@/model/experiment';
import { summaryOf } from './summary';

const POLL_MS = 3000;

type Details = Record<string, Experiment>;

/** Each experiment's detail; one that can't be read is left out. */
async function load(ids: string[]): Promise<Details> {
  const got = await Promise.all(ids.map((id) => experiment(id).then((e) => [id, e] as const, () => null)));
  return Object.fromEntries(got.filter((g) => g !== null));
}

const anyGoesOn = (d: Details) => Object.values(d).some((e) => goesOn(summaryOf(e).said.status));

/** The details of `ids` by id; empty until read. */
export function useDetails(ids: string[]): Details {
  const sorted = [...new Set(ids)].sort();
  const key = sorted.length ? `experiment-details:${sorted.join(',')}` : null;
  return useQuery(key, () => load(sorted), pollWhile(POLL_MS, anyGoesOn)).data ?? {};
}
