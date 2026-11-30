// What the assistant is never told about: pages and forms for keys, tokens, models and its own
// tool servers, and the requests they make.
import { isUnder } from '@/lib/url';

/** Pages of which only the path and the title are sent. */
const PRIVATE_PAGES = ['/settings/models', '/settings/tokens', '/settings/observability', '/settings/assistant', '/get-started', '/connect'];
/** What those pages call, wherever the call is made from: a refusal could repeat what was typed. */
const PRIVATE_CALLS = [
  '/api/models', '/api/tokens', '/api/connections', '/api/agents/check', '/api/observability', '/api/secrets',
  // Settings › Assistant: the person's memory, the assistant's own kit, and its tool servers.
  '/api/assistant/memory', '/api/assistant/kit', '/api/assistant/servers',
];

/** A page about keys, however its path is written: the router shows the same page. */
export const isPrivatePage = (pathname: string) => isUnder(pathname, PRIVATE_PAGES);
export const isPrivateCall = (path: string) => isUnder(path, PRIVATE_CALLS);

const holdsPassword = (form: Element) => form.querySelector('input[type="password" i]') !== null;

/** Whether `node` is in a form with a password field. */
export function inPrivateForm(node: Node | null): boolean {
  const el = node instanceof Element ? node : node?.parentElement;
  const form = el?.closest('form');
  return !!form && holdsPassword(form);
}

/** Whether `range` touches a form with a password field. */
export function touchesPrivateForm(range: Range): boolean {
  return [...document.querySelectorAll('form')].some((f) => range.intersectsNode(f) && holdsPassword(f));
}

/** `text` without sign-ins in addresses and without what looks like a key or token. */
export function redact(text: string): string {
  return text
    .replace(/(\w:\/\/)[^\s/@]+@/g, '$1…@')
    .replace(/\b(Bearer\s+)\S+/gi, '$1…')
    .replace(/\b(?:(?:sk|pk|rk|sd|gh[opsu]|github_pat|xox[a-z])[-_]|AKIA|AIza)[\w-]{8,}/g, '…');
}
