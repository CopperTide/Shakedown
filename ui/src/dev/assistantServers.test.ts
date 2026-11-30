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

  it('the first change of linear finds it changed meanwhile; one on the newer version goes through', () => {
    const linear = named('linear');
    const body = { name: 'linear', transport: 'http', url: 'https://mcp.linear.app/mcp', version: linear.version };
    expect(serversAnswer(`${L}/${linear.id}`, 'PUT', body)![0]).toBe(409);
    const newer = named('linear');
    expect(newer.version).toBe(linear.version + 1);
    expect(serversAnswer(`${L}/${linear.id}`, 'PUT', { ...body, version: newer.version })![0]).toBe(200);
  });

  it('tests, deletes, and refuses a taken name', () => {
    expect((serversAnswer(`${L}/srv-files/test`, 'POST', {})![1] as { ok: boolean }).ok).toBe(false);
    expect(serversAnswer(L, 'POST', { name: 'github', transport: 'http', url: 'https://x.example' })![0]).toBe(409);
    expect(serversAnswer(`${L}/srv-github`, 'DELETE', {})![0]).toBe(200);
    expect(serversAnswer(`${L}/srv-github`, 'DELETE', {})![0]).toBe(404);
  });
});
