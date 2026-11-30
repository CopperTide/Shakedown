// Where the page is in the app, how to open another page, and which paths the assistant may open
// or act on.
import { basePath } from '@/api/core';
import { inApp, isUnder, routedPath } from '@/lib/url';

const BASE = basePath(import.meta.env.BASE_URL);

/** Pages that hold keys and the assistant's own permissions: it may open them and point there, never act. */
const LOCKED = ['/settings', '/get-started', '/connect'];

let pathname = '';
let search = '';
let navigate: ((path: string) => void) | null = null;

/** The router's place and how it opens a page; kept by the hook that mounts the assistant's hands. */
export function setPlace(p: string, s: string) { [pathname, search] = [p, s]; }
export function setNavigate(nav: ((path: string) => void) | null) { navigate = nav; }

export const place = () => ({ pathname, search });

/** Opens `path` in this tab, as a link in the app would. */
export function openPath(path: string): void {
  if (!navigate) throw new Error('The page can’t open other pages yet. Try again in a moment.');
  navigate(path);
}

/** Whether nothing may be acted on at `path`, not even after a yes, however the path is written. */
export const isLocked = (path: string) => isUnder(path, LOCKED);

const isControl = (c: string) => c.charCodeAt(0) < 32 || c.charCodeAt(0) === 127;

/** Whether `text` holds `//`, a backslash or a control character. */
const isOdd = (text: string) => text.includes('//') || text.includes('\\') || [...text].some(isControl);

/**
 * `v` when it is a path of this app the assistant may open: one `/`, and neither as written nor
 * as the router reads it a `//`, backslash, control character, `.` or `..` part, or `/api`.
 */
export function appPath(v: unknown): string | null {
  const path = inApp(v);
  if (!path) return null;
  const at = routedPath(path);
  const dots = at.split('/').some((p) => p === '.' || p === '..');
  return isOdd(path) || isOdd(at) || dots || isUnder(at, ['/api']) ? null : path;
}

/** Where a link of this app goes, as the router names it; null for one that leaves the app or downloads. */
export function linkPath(a: HTMLAnchorElement): string | null {
  if (a.hasAttribute('download') || a.target === '_blank') return null;
  let url: URL;
  try { url = new URL(a.href, location.href); } catch { return null; }
  if (url.origin !== location.origin || !(url.pathname === BASE || url.pathname.startsWith(`${BASE}/`))) return null;
  return appPath((url.pathname.slice(BASE.length) || '/') + url.search);
}
