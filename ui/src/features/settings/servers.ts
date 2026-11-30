// Editing a tool server: the settings as they were read, the person's draft, and, after a save that
// came too late, the newer settings beside theirs. Secrets are never read back: the draft only says
// whether to keep, replace or remove the saved one, and holds what was typed until it is sent.
import type { ServerSettings, ToolServer, Transport } from '@/model/assistant';

/** shaked's limits (`servers/settings.rs`): the longest secret or value, the most arguments and variables, the longest command and URL. */
export const MAX_VALUE = 4096;
export const MAX_ARGS = 50;
const MAX_COMMAND = 1024;
const MAX_URL = 2048;
/** The header the secret goes in when none is named. */
export const DEFAULT_HEADER = 'Authorization';

/** An HTTP server's secret: keep the saved one, send a new one, or remove it. */
export type SecretEdit = { mode: 'keep' } | { mode: 'set'; value: string } | { mode: 'remove' };
/**
 * One variable of a program. `key` only tells rows apart on screen. `saved`: shaked holds its value,
 * which an empty `value` keeps and a typed one replaces. Removing the row removes the variable.
 */
export interface EnvRow { key: number; name: string; value: string; saved: boolean }

/** `args`: one argument a line, as typed. */
export interface ServerDraft {
  name: string; transport: Transport;
  url: string; header: string; secret: SecretEdit;
  command: string; args: string; env: EnvRow[];
}

/** `base`: the server the draft started from (null for a new one). `newer`: one saved meanwhile, shown until the person picks. */
export interface ServerEdit { base: ToolServer | null; draft: ServerDraft; newer: ToolServer | null }

/** Whether `base` has a saved secret that a draft of `transport` could keep. */
const savedFor = (base: ToolServer | null, transport: Transport) => !!base?.has_secret && base.transport === transport;

/** The names of the variables whose values `base` holds. */
const savedNames = (base: ToolServer | null) => (savedFor(base, 'stdio') ? base!.env : []);

/** The draft's secret and variables against `base`: what it doesn't hold can't be kept. */
function fitted(d: ServerDraft, base: ToolServer | null): ServerDraft {
  const secret: SecretEdit = d.secret.mode !== 'set' && !savedFor(base, 'http') ? { mode: 'set', value: '' } : d.secret;
  // A value typed anew stays, as a new variable; one to keep that `base` doesn't hold goes.
  const held = savedNames(base);
  const env = d.env.flatMap((r) => (!r.saved || held.includes(r.name) ? [r] : r.value ? [{ ...r, saved: false }] : []));
  return { ...d, secret, env };
}

let rowKey = 0;
/** A row of a variable; `saved` for one whose value shaked holds. */
export const envRow = (name = '', value = '', saved = false): EnvRow => ({ key: ++rowKey, name, value, saved });

const EMPTY: ToolServer = {
  id: '', name: '', transport: 'http', url: null, header: null, command: null, args: [], env: [],
  has_secret: false, version: 0, created_at: '', updated_at: '',
};

export function draftOf(base: ToolServer | null): ServerDraft {
  const s = base ?? EMPTY;
  const draft: ServerDraft = {
    name: s.name, transport: s.transport, url: s.url ?? '', header: s.header ?? '',
    secret: { mode: 'keep' }, command: s.command ?? '', args: s.args.join('\n'), env: savedNames(base).map((n) => envRow(n, '', true)),
  };
  return fitted(draft, base);
}

export const editing = (s: ToolServer | null): ServerEdit => ({ base: s, draft: draftOf(s), newer: null });

/** The draft without what only tells rows apart. */
const comparable = (d: ServerDraft) => JSON.stringify({ ...d, env: d.env.map(({ name, value, saved }) => [name, value, saved]) });

export const isDirty = (e: ServerEdit) => comparable(e.draft) !== comparable(draftOf(e.base));

/** The arguments: one a line, never split on spaces. Spaces at either end and empty lines are dropped. */
export const parseArgs = (text: string): string[] => text.split('\n').map((a) => a.trim()).filter(Boolean);

/** `NAME=value` typed or pasted into a name: the name and the value apart; null for a plain name. */
export function splitPair(text: string): { name: string; value: string } | null {
  const at = text.indexOf('=');
  return at < 0 ? null : { name: text.slice(0, at).trim(), value: text.slice(at + 1) };
}

/** An argument as a shell would need it, so that where one ends is plain to see. */
const quoted = (arg: string) => (/^[\w@%+=:,./-]+$/.test(arg) ? arg : `'${arg.replace(/'/g, `'\\''`)}'`);

/** The command line the program runs with, for the person to check. */
export const commandLine = (command: string, args: string[]) => [command.trim(), ...args].map(quoted).join(' ');

const sameArgs = (a: string[], b: string[]) => a.length === b.length && a.every((x, i) => x === b[i]);

/** Whether the draft goes to another address or program than `base`: then shaked drops the saved secret. */
export function movesAway(base: ToolServer | null, d: ServerDraft): boolean {
  if (!base || base.transport !== d.transport) return false;
  if (d.transport === 'http') return d.url.trim() !== (base.url ?? '');
  return d.command.trim() !== (base.command ?? '') || !sameArgs(parseArgs(d.args), base.args);
}

const names = (list: string[]) => (list.length ? ` (${list.join(', ')})` : '');

/** The saved variables the draft keeps, with no new value typed. */
const kept = (d: ServerDraft) => d.env.filter((r) => r.saved && !r.value).map((r) => r.name);

/** What saving would remove that the person didn't ask to remove, in words; null when nothing. */
export function clearedBySave({ base, draft }: ServerEdit): string | null {
  if (!base?.has_secret) return null;
  if (base.transport !== draft.transport) {
    return base.transport === 'http'
      ? 'A program doesn’t take a URL’s secret: saving removes the saved secret.'
      : `A URL server doesn’t take a program’s variables: saving removes the saved variables${names(base.env)}.`;
  }
  if (!movesAway(base, draft)) return null;
  if (draft.transport === 'http') {
    return draft.secret.mode === 'keep' ? 'A new URL removes the saved secret, so that a new address never gets it. Type it again below if this server needs it.' : null;
  }
  const lost = kept(draft);
  return lost.length
    ? `A new command or new arguments remove all saved values${names(lost)}, so that another program never gets them. Type again below each value it needs.`
    : null;
}

const bytes = (text: string) => new TextEncoder().encode(text).length;
const NAME = /^[a-z0-9][a-z0-9-]{0,39}$/;
const VARIABLE = /^[A-Za-z_][A-Za-z0-9_]*$/;
/** The characters a header's name may have (RFC 9110 `token`). */
const HEADER = /^[!#$%&'*+.^_`|~0-9A-Za-z-]+$/;

/** The variables that will be sent: new rows left wholly empty don't count. */
const filled = (rows: EnvRow[]) => rows.filter((r) => r.saved || r.name.trim() || r.value);

function urlProblem(text: string): string | null {
  const url = text.trim();
  if (!url) return 'Type the server’s URL, such as https://mcp.example.com/mcp.';
  if (url.length > MAX_URL) return `A URL has at most ${MAX_URL.toLocaleString('en-US')} characters.`;
  let parsed: URL;
  try { parsed = new URL(url); } catch { return `“${url}” isn’t a URL. Type the whole address, starting with https://.`; }
  if (!/^https?:$/.test(parsed.protocol)) return 'A tool server’s URL starts with https:// or http://.';
  if (parsed.username || parsed.password) return 'Put a sign-in in the secret, not in the URL: the URL is shown, the secret never is.';
  return null;
}

function httpProblem(d: ServerDraft): string | null {
  const header = d.header.trim();
  if (header && !HEADER.test(header)) return `“${header}” can’t be the name of a header. Use letters, digits and dashes, such as X-Api-Key.`;
  const secret = d.secret.mode === 'set' ? d.secret.value : '';
  if (/[\r\n]/.test(secret)) return 'The secret goes in one header: it must be one line.';
  if (bytes(secret) > MAX_VALUE) return `The secret has at most ${MAX_VALUE.toLocaleString('en-US')} bytes.`;
  return urlProblem(d.url);
}

function envProblem(rows: EnvRow[]): string | null {
  if (rows.length > MAX_ARGS) return `A program has at most ${MAX_ARGS} variables.`;
  const seen = new Set<string>();
  for (const { name: raw, value, saved } of rows) {
    const name = raw.trim();
    if (!name) return 'Give each variable a name, or remove it.';
    if (!VARIABLE.test(name)) return `“${name}” can’t be a variable’s name: use letters, digits and _, not starting with a digit.`;
    if (seen.has(name)) return `${name} is there twice. Remove one of them.`;
    if (!value && !saved) return `Type a value for ${name}, or remove it.`;
    if (bytes(value) > MAX_VALUE) return `The value of ${name} has more than ${MAX_VALUE.toLocaleString('en-US')} bytes.`;
    seen.add(name);
  }
  return null;
}

function stdioProblem(d: ServerDraft): string | null {
  const command = d.command.trim();
  if (!command) return 'Type the program’s command, such as npx.';
  if (command.length > MAX_COMMAND) return `A command has at most ${MAX_COMMAND.toLocaleString('en-US')} characters.`;
  const args = parseArgs(d.args);
  if (args.length > MAX_ARGS) return `A program has at most ${MAX_ARGS} arguments.`;
  if (args.some((a) => bytes(a) > MAX_VALUE)) return `An argument has at most ${MAX_VALUE.toLocaleString('en-US')} bytes.`;
  return envProblem(filled(d.env));
}

/** Why the draft can't be saved, the first thing to fix; null when it can. shaked checks the same again. */
export function problemOf(d: ServerDraft): string | null {
  if (!NAME.test(d.name)) return 'A name has 1 to 40 lowercase letters, digits and dashes, starting with a letter or digit, such as github.';
  return d.transport === 'http' ? httpProblem(d) : stdioProblem(d);
}

/** The secret to send: left out keeps the saved one, empty removes it. */
function secretOf(base: ToolServer | null, s: SecretEdit): Pick<ServerSettings, 'secret'> {
  if (s.mode === 'keep') return {};
  if (s.mode === 'remove') return { secret: '' };
  return s.value ? { secret: s.value } : savedFor(base, 'http') ? { secret: '' } : {};
}

/**
 * The variables to send. Left out keeps every saved one. In it, `null` keeps one, a value replaces
 * it, and a name left out is removed. A new command line keeps none, so `null` is never sent with it.
 */
function envOf(base: ToolServer | null, d: ServerDraft): Pick<ServerSettings, 'env'> {
  const moved = movesAway(base, d);
  const rows = filled(d.env).filter((r) => !(moved && r.saved && !r.value));
  const held = savedNames(base);
  const untouched = !moved && rows.length === held.length && rows.every((r) => r.saved && !r.value);
  if (untouched || (!rows.length && !held.length)) return {};
  return { env: Object.fromEntries(rows.map((r) => [r.name.trim(), r.saved && !r.value ? null : r.value])) };
}

/** What adding or changing the server sends: only the fields of its transport, and the version it changes. */
export function bodyOf({ base, draft: d }: ServerEdit): ServerSettings {
  const version = base ? { version: base.version } : {};
  if (d.transport === 'http') {
    const header = d.header.trim() ? { header: d.header.trim() } : {};
    return { name: d.name, transport: 'http', url: d.url.trim(), ...header, ...secretOf(base, d.secret), ...version };
  }
  return { name: d.name, transport: 'stdio', command: d.command.trim(), args: parseArgs(d.args), ...envOf(base, d), ...version };
}

/**
 * After a change was refused (409): `now` is the server as it is saved now. Gone: it was deleted
 * meanwhile. No newer: the refusal had another reason (a taken name), so null.
 */
export function refusedFor(e: ServerEdit, now: ToolServer | undefined): ServerEdit | 'gone' | null {
  if (!now) return 'gone';
  return e.base && now.version === e.base.version ? null : { ...e, newer: now };
}

/** Goes on with the draft against the newer settings: the next save replaces them, as the person chose. */
export const keepMine = (e: ServerEdit): ServerEdit => (e.newer ? { base: e.newer, draft: fitted(e.draft, e.newer), newer: null } : e);

/** Drops the draft for the newer settings. */
export const takeNewer = (e: ServerEdit): ServerEdit => (e.newer ? editing(e.newer) : e);

/** Goes on with the draft as a new server, after the one it changed was deleted: nothing is saved to keep. */
export const asNew = (e: ServerEdit): ServerEdit => ({ base: null, draft: fitted(e.draft, null), newer: null });

/** Where a server is: its URL, or its command line. */
export const addressOf = (s: ToolServer) => (s.transport === 'http' ? s.url ?? '' : commandLine(s.command ?? '', s.args));
