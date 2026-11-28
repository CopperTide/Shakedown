import VendorConnectionHelp from './catalog/VendorConnectionHelp';
import ConnectAccount from './catalog/ConnectAccount';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import type { Connector } from '@/model/project';
import { ChoiceField, TextField } from '../fields';

/** How runs use a connector. */
export const MODES: { value: Connector['mode']; label: string }[] = [{ value: 'real', label: 'Real system' }, { value: 'replay', label: 'Record, then replay' }, { value: 'stand-in', label: 'Stand-in' }];

/** What each way means; a stand-in is played by the world's runtime, when it has one. */
export function modesHint(runtime?: string) {
  const standIn = runtime ? `played by the runtime ${runtime}` : 'pick a runtime that plays it';
  return `Real system: needs its configuration.\nRecord, then replay: called once, then replayed.\nStand-in: ${standIn}.`;
}

const KEY_HINT = 'A name from the key store, never the key itself.';

/** The connector the form describes, without empty fields. */
export function connectorOf(f: Record<string, string>): Connector {
  f = Object.fromEntries(Object.entries(f).map(([key, value]) => [key, value.trim()]));
  const c: Connector = { id: f.id, label: f.label, mode: (f.mode || 'real') as Connector['mode'] };
  if (f.product) c.product = f.product;
  if (f.mcp) c.mcp = f.mcp;
  if (f.openapi) c.openapi = f.openapi;
  if (f.key) c.auth = { key: f.key };
  else if (f.env) c.auth = { env: f.env };
  return c;
}

export default function AddConnector({ onAdd, initial = {}, runtime, submitLabel = 'Add connector' }: { onAdd: (c: Connector) => string | void; initial?: Record<string, string>; runtime?: string; submitLabel?: string }) {
  const [f, setF] = useState<Record<string, string>>({ mode: 'real', ...initial });
  const [error, setError] = useState('');
  const field = (k: string) => ({ value: f[k] ?? '', onChange: (v: string) => setF({ ...f, [k]: v }) });
  return (
    <Card title="Add a connector">
      {error && <p role="alert" className="px-4 pt-3 text-sm text-alarm">{error}</p>}
      <div className="grid gap-3 p-[18px] md:grid-cols-2">
        <TextField label="Connector id" mono placeholder="mes" {...field('id')} />
        <TextField label="Connector name" placeholder="Larkspur MES" {...field('label')} />
        <ChoiceField label="How runs use it" hint={modesHint(runtime)} value={(f.mode ?? 'real') as Connector['mode']} options={MODES} onChange={(v) => setF({ ...f, mode: v })} />
        <TextField label="Product" hint="The product identifier." placeholder="sap-s4hana" {...field('product')} />
        <TextField label="MCP server URL" mono placeholder="https://…/mcp" {...field('mcp')} />
        <TextField label="OpenAPI URL or spec file" mono placeholder="https://…/openapi.json" {...field('openapi')} />
        <TextField label="Key-store name" mono hint={KEY_HINT} placeholder="carrier-key" {...field('key')} />
        <TextField label="Or environment variable" mono placeholder="CARRIER_TOKEN" {...field('env')} />
      </div>
      <div className="grid gap-3 px-[18px] pb-4">
        <VendorConnectionHelp product={f.product} onUrl={(openapi) => setF((prev) => ({ ...prev, openapi }))} />
        {f.mcp && <ConnectAccount url={f.mcp.trim()} protocol="mcp" keyName={f.key} onKey={(key) => setF((prev) => ({ ...prev, key }))} />}
        {f.openapi && <ConnectAccount url={f.openapi.trim()} protocol="openapi" keyName={f.key} onKey={(key) => setF((prev) => ({ ...prev, key }))} />}
      </div>
      <div className="flex justify-end border-t border-line px-[18px] py-2.5">
        <Button disabled={!f.id?.trim() || !f.label?.trim()} onClick={() => { const problem = onAdd(connectorOf(f)); setError(problem || ''); if (!problem) setF({ mode: 'real', ...initial }); }}>{submitLabel}</Button>
      </div>
    </Card>
  );
}

