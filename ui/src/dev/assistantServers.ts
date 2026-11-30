// Dev only: /api/assistant/servers as shaked answers it. A secret goes in and never comes out, a
// new address or command line drops it, a variable sent as null keeps its saved value only on the
// same command line, and a change on an older version is refused. A save answers with warnings
// about arguments that look like relative paths, and never refuses them. The first
// change of `linear` finds it changed meanwhile, to show the newer settings beside yours.
import type { ServerSettings, ServerTest, ToolServer } from '@/model/assistant';

const at = new Date(Date.now() - 86_400_000).toISOString();
const row = (s: Partial<ToolServer> & Pick<ToolServer, 'id' | 'name' | 'transport'>): ToolServer =>
  ({ url: null, header: null, command: null, args: [], env: [], has_secret: false, version: 1, created_at: at, updated_at: at, ...s });

let servers: ToolServer[] = [
  row({ id: 'srv-github', name: 'github', transport: 'http', url: 'https://api.githubcopilot.com/mcp/', header: 'Authorization', has_secret: true, version: 3 }),
  row({ id: 'srv-linear', name: 'linear', transport: 'http', url: 'https://mcp.linear.app/mcp', header: 'Authorization' }),
  row({
    id: 'srv-files', name: 'files', transport: 'stdio', command: 'npx',
    args: ['-y', '@scope/server-files', '/Users/you/Shop notes'], env: ['NOTES_TOKEN', 'LOG_LEVEL'], has_secret: true, version: 2,
  }),
];
let changedMeanwhile = false;

const TESTS: Record<string, ServerTest> = {
  'srv-github': {
    ok: true,
    tools: [
      { name: 'search_issues', description: 'Searches issues and pull requests in the repositories you can see.' },
      { name: 'create_issue', description: 'Opens an issue with a title and body.' },
      { name: 'get_file_contents', description: 'Reads a file of a repository.' },
    ],
    left_out: ['a tool named "Delete Repo!" was left out: a name is 1 to 64 letters, digits, "_" and "-"'],
  },
  'srv-files': { ok: false, error: 'files ended before it answered (exit status 1). What it wrote last:\nnpm ERR! 404 Not Found - GET https://registry.example.com/@scope%2fserver-fils' },
};

const NAME = /^[a-z0-9][a-z0-9-]{0,39}$/;

/** What shaked would refuse about `s`, or null; it checks more, the page checks the same first. */
function refusal(s: ServerSettings, id: string | null): string | null {
  if (!NAME.test(s.name)) return `a server's name is 1 to 40 lowercase letters, digits and dashes, starting with a letter or digit; "${s.name}" isn't`;
  if (servers.some((x) => x.name === s.name && x.id !== id)) return `there is already a tool server named "${s.name}": choose another name`;
  return null;
}

/** Where a server is: a URL with its header, or a command line. */
const reach = (s: ServerSettings): Pick<ToolServer, 'url' | 'header' | 'command' | 'args'> => (s.transport === 'http'
  ? { url: s.url ?? null, header: s.header || 'Authorization', command: null, args: [] }
  : { url: null, header: null, command: s.command ?? null, args: s.args ?? [] });

/** The secret `s` leaves: a new one, none, or the saved one while the address stays. A `null` variable keeps its saved value. */
function secretOf(s: ServerSettings, old: ToolServer | undefined, moved: boolean): Pick<ToolServer, 'has_secret' | 'env'> {
  const given = s.transport === 'http' ? s.secret : s.env && Object.keys(s.env).join('\n');
  if (old && given === undefined && !moved) return { has_secret: old.has_secret, env: old.env };
  const env = Object.keys(s.env ?? {});
  return { has_secret: s.transport === 'http' ? !!given : env.length > 0, env };
}

/** shaked's refusal of a `null` variable (`store/assistant_servers.rs`): only a change on the same command line has a value to keep. */
function keptRefusal(s: ServerSettings, old: ToolServer | undefined): string | null {
  const kept = Object.entries(s.env ?? {}).filter(([, v]) => v === null).map(([k]) => k);
  if (!kept.length) return null;
  const notKept = (why: string) => `the saved value of ${kept.join(', ')} can't be kept: ${why}. Give its value again`;
  if (!old) return notKept('nothing is saved for this server yet');
  const where = reach(s);
  if (JSON.stringify([old.command, old.args]) !== JSON.stringify([where.command, where.args])) {
    return notKept('the command or its arguments change, and a saved value never goes to another program');
  }
  const unsaved = kept.find((k) => !old.env.includes(k));
  return unsaved ? `${unsaved} has no saved value to keep. Give its value` : null;
}

/** The row `s` makes of `old`: the secret goes with a new address or command line, unless a new one comes. */
function rowOf(s: ServerSettings, old?: ToolServer): ToolServer {
  const now = new Date().toISOString();
  const where = reach(s);
  const moved = !old || JSON.stringify([old.url, old.command, old.args]) !== JSON.stringify([where.url, where.command, where.args]);
  return row({
    id: old?.id ?? `srv-${s.name}-${Date.now()}`, name: s.name, transport: s.transport, version: (old?.version ?? 0) + 1,
    created_at: old?.created_at ?? now, updated_at: now, ...where, ...secretOf(s, old, moved),
  });
}

const FILES = /\.(py|js|mjs|cjs|ts|rb|php|jar|sh|json|ya?ml|toml)$/;

/** shaked's test of an argument that looks like a relative path (`servers/settings.rs` `relative_path`). */
function relativePath(arg: string): boolean {
  const eq = arg.indexOf('=');
  const value = !arg.startsWith('-') ? arg : eq < 0 ? '' : arg.slice(eq + 1);
  if (value.includes('://')) return false;
  return value.split(':').some((part) => /^(\.\/|\.\.\/|~\/)/.test(part) || ['.', '..', '~'].includes(part)
    || (FILES.test(part) && !part.startsWith('/') && !part.startsWith('@')));
}

/** `row` as a save answers it: with what may not work as meant, never a refusal. */
const saved = (row: ToolServer, s: ServerSettings) => ({
  ...row,
  warnings: (s.args ?? []).filter(relativePath).map((arg) => `The argument ${JSON.stringify(arg)} looks like a path relative to a folder. The program starts in an empty folder of its own, where it finds nothing: use an absolute path, such as /Users/you/project/${arg.replace(/^[./~]+/, '')}`),
});

function change(id: string, s: ServerSettings): [number, unknown] {
  const old = servers.find((x) => x.id === id);
  if (!old) return [404, { error: `there is no tool server ${id}` }];
  if (old.name === 'linear' && !changedMeanwhile) {
    changedMeanwhile = true;
    servers = servers.map((x) => (x.id === id ? { ...x, url: 'https://mcp.linear.app/sse', has_secret: true, version: x.version + 1 } : x));
  }
  const now = servers.find((x) => x.id === id)!;
  if (s.version !== now.version) return [409, { error: 'this server was changed meanwhile: load it again and make your change on that' }];
  const why = refusal(s, id);
  if (why) return [why.startsWith('there is already') ? 409 : 400, { error: why }];
  const kept = keptRefusal(s, now);
  if (kept) return [400, { error: kept }];
  const next = rowOf(s, now);
  servers = servers.map((x) => (x.id === id ? next : x));
  return [200, saved(next, s)];
}

function add(s: ServerSettings): [number, unknown] {
  const why = refusal(s, null) ?? keptRefusal(s, undefined);
  if (why) return [why.startsWith('there is already') ? 409 : 400, { error: why }];
  const next = rowOf(s);
  servers = [...servers, next].sort((a, b) => a.name.localeCompare(b.name));
  return [200, saved(next, s)];
}

/** A request to the tool servers answered; null for any other address. */
export function serversAnswer(pathname: string, method: string, body: Record<string, unknown>): [number, unknown] | null {
  if (pathname === '/api/assistant/servers') return method === 'POST' ? add(body as unknown as ServerSettings) : [200, { servers }];
  const m = /^\/api\/assistant\/servers\/([^/]+)(\/test)?$/.exec(pathname);
  if (!m) return null;
  const id = decodeURIComponent(m[1]);
  const found = servers.find((x) => x.id === id);
  if (m[2]) return found ? [200, TESTS[id] ?? { ok: true, tools: [{ name: 'list_issues', description: 'Lists issues.' }], left_out: [] }] : [404, { error: `there is no tool server ${id}` }];
  if (method === 'PUT') return change(id, body as unknown as ServerSettings);
  if (method !== 'DELETE') return null;
  servers = servers.filter((x) => x.id !== id);
  return found ? [200, { deleted: id }] : [404, { error: `there is no tool server ${id}` }];
}
