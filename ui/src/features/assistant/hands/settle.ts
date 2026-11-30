// Waits until the page has settled: its path is the one asked for, and its DOM and its own requests
// have been quiet for a moment. Timers only: a hidden tab gets no animation frames.
import { traffic } from '@/api/client';
import { routedPath } from '@/lib/url';
import { onSurface } from '../surface';
import { place } from './where';

export const QUIET_MS = 300;
export const SETTLE_MAX_MS = 5000;
const EVERY_MS = 50;

const sleep = (ms: number) => new Promise<void>((done) => { setTimeout(done, ms); });

/**
 * True once settled; false when it was still busy after `max` milliseconds or `stop` was aborted.
 * `pathname`: the path the page must be at, as the router reads it (a query is ignored).
 */
export async function settle(stop: AbortSignal, pathname?: string, max = SETTLE_MAX_MS): Promise<boolean> {
  let changed = Date.now();
  const seen = new MutationObserver((records) => {
    if (records.some((r) => !onSurface(r.target))) changed = Date.now();
  });
  seen.observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true });
  try {
    for (const until = Date.now() + max; Date.now() < until && !stop.aborted;) {
      await sleep(EVERY_MS);
      const now = Date.now();
      const quiet = now - changed >= QUIET_MS && traffic.open === 0 && now - traffic.last >= QUIET_MS;
      if (quiet && (pathname === undefined || routedPath(place().pathname) === routedPath(pathname))) return true;
    }
    return false;
  } finally {
    seen.disconnect();
  }
}
