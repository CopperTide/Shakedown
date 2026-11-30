// Paths and queries with their values encoded once, here: for shaked's API and the UI's own routes.

/** A path whose interpolated values are encoded as segments: path`/api/branches/${id}/rows`. */
export function path(strings: TemplateStringsArray, ...values: (string | number)[]): string {
  return strings.reduce((out, s, i) => out + s + (i < values.length ? encodeURIComponent(values[i]) : ''), '');
}

/** "?a=1&b=x%2Fy": a query, in the order given, each value encoded. */
export const qs = (params: Record<string, string | number>) =>
  `?${Object.entries(params).map(([k, v]) => `${k}=${encodeURIComponent(v)}`).join('&')}`;

const ESCAPE = /^%[0-9a-f]{2}$/i;
const bytes = new TextEncoder();

/** `text` with each `%XX` made the byte it stands for, and the rest kept as it is, broken escapes too. */
function decoded(text: string): string {
  const parts = text.split(/(%[0-9a-f]{2})/i);
  const all = parts.flatMap((p) => (ESCAPE.test(p) ? [parseInt(p.slice(1), 16)] : [...bytes.encode(p)]));
  return new TextDecoder().decode(new Uint8Array(all));
}

/**
 * The path as the router matches it, for every check of where a page is: without its query or
 * fragment, decoded (`%2F` as `/`, which is the safe reading), in lower case, without a trailing
 * slash. shaked checks paths the same way (`assistant/hands/rules.rs`).
 */
export function routedPath(path: string): string {
  return decoded(path.split(/[?#]/)[0]).toLowerCase().replace(/\/+$/, '') || '/';
}

/** Whether `path` is one of `roots` or below one, however it is written. */
export function isUnder(path: string, roots: string[]): boolean {
  const at = routedPath(path);
  return roots.some((r) => at === r || at.startsWith(`${r}/`));
}

/**
 * `v` when it is a path inside the app, else null. Browsers read `//host` and `/\host` as other
 * sites, and drop tabs and line breaks first, so none of those is one.
 */
export const inApp = (v: unknown): string | null => (typeof v === 'string' && /^\/(?!\/)[^\\\s]*$/.test(v) ? v : null);
