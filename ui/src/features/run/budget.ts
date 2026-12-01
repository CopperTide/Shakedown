// A branch's spend cap as the run page and the fork panel show it, and the cap a fork asks for.
import { capOf } from '@/features/editors/experiment/budget';
import { usd } from '@/lib/format';
import type { Budget } from '@/model/types';

export { capOf };

/** "$1.23 of $4.00" (or "$4.00" when the spend is unknown); null without a cap. `spent` is the branch's own spend (a
 * fork's from its fork point, which is what its cap holds): the live estimate while it runs, else its recorded cost. */
export function capLine(budget: Budget | undefined, spent: number | null): string | null {
  const cap = budget?.max_cost_usd;
  if (cap == null) return null;
  const shown = budget?.estimate_usd ?? spent;
  return shown == null ? usd(cap) : `${usd(shown)} of ${usd(cap)}`;
}

/** Why the fork's cap can't be sent, if it can't: a positive number of dollars, or empty. */
export function forkCapProblem(text: string): string | null {
  const cap = capOf(text);
  if (cap === undefined) return null;
  return Number.isFinite(cap) && cap > 0 ? null : "The spend cap is a positive number of dollars, or empty for this run's cap";
}

/** What the cap field shows when it is empty: the parent's cap the fork keeps. */
export function inheritedCapText(budget: Budget | undefined): string {
  const cap = budget?.max_cost_usd;
  return cap == null ? 'No cap (as this run)' : `${usd(cap)} (this run's cap)`;
}
