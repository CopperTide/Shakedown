// The dev fixture of the tool servers answers as shaked does: no secret comes back, a new address
// drops it, and a late change is refused.
import { describe, expect, it } from 'vitest';
import type { ToolServer } from '@/model/assistant';
import { serversAnswer } from './assistantServers';

const L = '/api/assistant/servers';
const list = () => (serversAnswer(L, 'GET', {})![1] as { servers: ToolServer[] }).servers;
const named = (name: string) => list().find((s) => s.name === name)!;

describe('the tool servers fixture', () => {
  it('never gives a secret back, and a new URL drops it unless a new one comes', () => {
    const [status, added] = serversAnswer(L, 'POST', { name: 'jira', transport: 'http', url: 'https://a.example/mcp', secret: 'Bearer s' })!;
    expect(status).toBe(200);
    expect(JSON.stringify(list())).not.toContain('Bearer s');
    const row = added as ToolServer;
    expect(row.has_secret).toBe(true);
    const [, moved] = serversAnswer(`${L}/${row.id}`, 'PUT', { name: 'jira', transport: 'http', url: 'https://b.example/mcp', version: row.version })!;
    expect((moved as ToolServer).has_secret).toBe(false);
  });

  it('warns about an argument that looks like a relative path, and still saves it', () => {
    const [status, added] = serversAnswer(L, 'POST', { name: 'local', transport: 'stdio', command: 'python3', args: ['./server.py', '-m', 'mod', '@x/y', '/abs/a.py'] })!;
    expect(status).toBe(200);
    const { warnings, ...row } = added as ToolServer & { warnings: string[] };
    expect(warnings).toEqual([expect.stringMatching(/^The argument "\.\/server\.py" looks like a path relative to a folder\. .*\/Users\/you\/project\/server\.py$/)]);
    expect(list().find((s) => s.id === row.id)).not.toHaveProperty('warnings');
    const [, changed] = serversAnswer(`${L}/${row.id}`, 'PUT', { name: 'local', transport: 'stdio', command: 'python3', args: ['/abs/a.py'], version: row.version })!;
    expect((changed as { warnings: string[] }).warnings).toEqual([]);
  });

  it('the first change of linear finds it changed meanwhile; one on the newer version goes through', () => {
    const linear = named('linear');
    const body = { name: 'linear', transport: 'http', url: 'https://mcp.linear.app/mcp', version: linear.version };
    expect(serversAnswer(`${L}/${linear.id}`, 'PUT', body)![0]).toBe(409);
    const newer = named('linear');
    expect(newer.version).toBe(linear.version + 1);
    expect(serversAnswer(`${L}/${linear.id}`, 'PUT', { ...body, version: newer.version })![0]).toBe(200);
  });

  it('a null variable keeps its saved value, only on the same command line', () => {
    const files = named('files');
    const body = { name: 'files', transport: 'stdio', command: files.command, args: files.args, version: files.version };
    const [ok, kept] = serversAnswer(`${L}/${files.id}`, 'PUT', { ...body, env: { NOTES_TOKEN: null, NEW: 'x' } })!;
    expect(ok).toBe(200);
    expect((kept as ToolServer).env).toEqual(['NOTES_TOKEN', 'NEW']);
    const again = { ...body, version: (kept as ToolServer).version };
    expect(serversAnswer(`${L}/${files.id}`, 'PUT', { ...again, env: { LOG_LEVEL: null } })![1]).toEqual({ error: 'LOG_LEVEL has no saved value to keep. Give its value' });
    const [moved, why] = serversAnswer(`${L}/${files.id}`, 'PUT', { ...again, args: ['-y'], env: { NOTES_TOKEN: null } })!;
    expect([moved, why]).toEqual([400, { error: expect.stringMatching(/saved value of NOTES_TOKEN can't be kept: the command or its arguments change/) }]);
    expect(serversAnswer(L, 'POST', { name: 'new', transport: 'stdio', command: 'npx', env: { A: null } })![0]).toBe(400);
  });

  it('tests, deletes, and refuses a taken name', () => {
    expect((serversAnswer(`${L}/srv-files/test`, 'POST', {})![1] as { ok: boolean }).ok).toBe(false);
    expect(serversAnswer(L, 'POST', { name: 'github', transport: 'http', url: 'https://x.example' })![0]).toBe(409);
    expect(serversAnswer(`${L}/srv-github`, 'DELETE', {})![0]).toBe(200);
    expect(serversAnswer(`${L}/srv-github`, 'DELETE', {})![0]).toBe(404);
  });
});
