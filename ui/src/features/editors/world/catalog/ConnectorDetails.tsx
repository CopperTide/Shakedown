import { useState } from 'react';
import AddConnector from '../AddConnector';
import ConnectAccount from './ConnectAccount';
import { ExternalLink, Cable, Code2 } from 'lucide-react';
import type { Connector } from '@/model/project';
import { Button } from '@/components/ui/button';
import { Hint } from '@/components/ui/hint';
import SchemaInspector from './SchemaInspector';
import ConnectorBrand from './ConnectorBrand';
import type { CatalogEntry } from './catalog';

function Configuration({ connector: c }: { connector: Connector }) {
  const fields = [['Identifier', c.id], ['Run mode', c.mode], ['Product', c.product], ['MCP server', c.mcp], ['OpenAPI specification', c.openapi], ['Credential reference', c.auth?.key ? `Key store: ${c.auth.key}` : c.auth?.env ? `Environment: ${c.auth.env}` : 'None']];
  return <section className="grid gap-3"><h3 className="font-semibold"><Hint hint="Saved with the world. Saved endpoint and credential reference. Use Connect and inspect to check advertised operations now.">Saved configuration</Hint></h3><dl className="grid gap-3 text-sm">
    {fields.filter(([, v]) => v).map(([label, value]) => <div key={label}><dt className="text-xs text-muted">{label}</dt><dd className="mt-1 break-all font-mono text-xs">{value}</dd></div>)}
  </dl></section>;
}

function DetailHeader({ entry, connector }: { entry?: CatalogEntry; connector?: Connector }) {
  return <header className="flex items-center gap-3"><ConnectorBrand entry={entry} name={connector?.label} /><div><h2 className="text-lg font-semibold">{connector?.label ?? entry?.name}</h2><p className="text-xs text-muted">{entry?.vendor ?? 'Custom connector'} · {entry?.category ?? 'API & MCP'}</p></div></header>;
}

function EditConnection({ connector: c, onUpdate }: { connector: Connector; onUpdate: (c: Connector) => string | void }) {
  const [editing, setEditing] = useState(false);
  const { id, label, mode, product = '', mcp = '', openapi = '', auth = {} } = c;
  const { key = '', env = '' } = auth;
  return <><Button onClick={() => setEditing(!editing)}>{editing ? 'Close editor' : 'Edit connection'}</Button>{editing && <AddConnector key={id} initial={{ id, label, mode, product, mcp, openapi, key, env }} submitLabel="Update connector" onAdd={(next) => { const error = onUpdate(next); if (!error) setEditing(false); return error; }} />}</>;
}

export default function ConnectorDetails({ entry, connector, onChoose, onUpdate }: { entry?: CatalogEntry; connector?: Connector; onChoose?: () => void; onUpdate?: (c: Connector) => string | void }) {

  return <div className="flex min-w-0 flex-col gap-6 p-6">
    <DetailHeader entry={entry} connector={connector} />
    {entry && <>
      <div className="rounded-md border border-line bg-raised p-3 text-xs"><Hint hint="Explore the proposed scope and configure the world. A native CopperTide adapter is not yet verified."><strong>Planned adapter</strong></Hint></div>
      <section><h3 className="mb-2 flex items-center gap-2 text-sm font-semibold"><Cable className="size-4" />Interfaces</h3><div className="flex flex-wrap gap-2">{entry.protocols.map((p) => <span key={p} className="rounded border border-line px-2 py-1 text-xs">{p}</span>)}</div></section>
      <section><h3 className="mb-2 flex items-center gap-2 text-sm font-semibold"><Code2 className="size-4" /><Hint hint="A scope preview, not the agent's installed tools. Exact operations and permissions depend on the vendor and your deployment.">API areas</Hint></h3><ul className="divide-y divide-line rounded-md border border-line">{entry.areas.map((a) => <li key={a} className="px-3 py-2 text-sm">{a}</li>)}</ul></section>
      <section><h3 className="mb-2 text-sm font-semibold">Industries</h3><p className="text-sm text-muted">{entry.industries.join(' · ')}</p></section>
      <a href={entry.docs} target="_blank" rel="noreferrer" className="flex items-center gap-2 text-sm text-fg underline underline-offset-2">Vendor API documentation<ExternalLink className="size-3" /></a>
    </>}
    {connector && <Configuration connector={connector} />}
    {connector?.mcp && <ConnectAccount url={connector.mcp} protocol="mcp" keyName={connector.auth?.key} />}
    {connector?.openapi && <ConnectAccount url={connector.openapi} protocol="openapi" keyName={connector.auth?.key} />}
    {connector && onUpdate && <EditConnection connector={connector} onUpdate={onUpdate} />}
    <SchemaInspector />
    {onChoose && <Button onClick={onChoose}>Use configuration template</Button>}
  </div>;
}
