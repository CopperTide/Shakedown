// What an answer used, in words: one quiet line, and the details behind it.
import { duration, fmt, usd } from '@/lib/format';
import type { EndItem, Usage } from '@/model/assistant';

const promptTokens = (u: Usage) => u.input_tokens + u.cache_write_tokens + u.cache_read_tokens;

/** The share of the prompt that came from the cache, in whole percent; 0 when there was none. */
export function cachedPercent(u: Usage): number {
  const all = promptTokens(u);
  return all > 0 ? Math.round((100 * u.cache_read_tokens) / all) : 0;
}

/** The cost at list price, as far as it is known. */
export function costText(u: Usage, cost = u.cost_usd): string {
  if (!u.unpriced_calls) return usd(cost);
  return cost > 0 ? `at least ${usd(cost)}` : 'cost unknown';
}

export const seconds = (s: number) => (s < 1 ? 'under 1 s' : duration(s));

const ENDS: Record<EndItem['end'], string[]> = { done: [], stopped: ['Stopped'], failed: ['Failed'], limit: ['Reached its limit'] };

/** "12 s · $0.04 · 83% cached". */
export function endLine(e: EndItem): string {
  const cached = cachedPercent(e.usage);
  return [...(ENDS[e.end] ?? []), seconds(e.seconds), ...(e.usage.calls ? [costText(e.usage)] : []), ...(cached ? [`${cached}% cached`] : [])].join(' · ');
}

const tokens = (n: number) => fmt(n, 'tok');

/** The details: each a label and a value. */
export function usageRows(e: EndItem): [string, string][] {
  const { usage: u, helpers: h } = e;
  const rows: [string, string][] = [['Time', seconds(e.seconds)]];
  if (u.first_token_seconds != null) rows.push(['First words after', fmt(u.first_token_seconds, 's')]);
  rows.push(
    ['Model calls', String(u.calls)],
    ['Prompt tokens, new', tokens(u.input_tokens)], ['Prompt tokens, saved to the cache', tokens(u.cache_write_tokens)],
    ['Prompt tokens, from the cache', tokens(u.cache_read_tokens)], ['Answer tokens', tokens(u.output_tokens)],
    ['List price', costText(u)], ['List price without the cache', costText(u, u.uncached_cost_usd)],
  );
  if (h.calls) rows.push(['Part of it for helpers', `${costText(h)} · ${h.calls === 1 ? '1 call' : `${h.calls} calls`}`]);
  return rows;
}
