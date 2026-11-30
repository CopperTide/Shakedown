import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { addKey } from '@/api/models';
import { discoverConnector, type Discovery } from '@/api/connectors';
import DiscoveredOperations from './DiscoveredOperations';

interface Props { url: string; protocol: 'mcp' | 'openapi'; keyName?: string; onKey?: (key: string) => void }

function useConnection({ url, protocol, keyName, onKey }: Props) {
  const [secret, setSecret] = useState('');
  const [name, setName] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [saved, setSaved] = useState('');
  const [checked, setChecked] = useState<{ url: string; protocol: string; key: string; data: Discovery } | null>(null);
  const connect = async () => {
    setBusy(true); setError(''); setChecked(null);
    try {
      let key = keyName || '';
      if (secret) {
        const row = await addKey({ name: name.trim(), kind: 'custom', secret, base_url: url });
        key = row.name; setSecret(''); setSaved(key); onKey?.(key);
      }
      const data = await discoverConnector(url, protocol, key);
      setChecked({ url, protocol, key, data });
    } catch (e) { setError(e instanceof Error ? e.message : 'Connection failed.'); }
    finally { setBusy(false); }
  };
  const result = checked?.url === url && checked.protocol === protocol && checked.key === (keyName || '') ? checked.data : null;
  return { secret, setSecret, name, setName, busy, error, saved, result, connect };
}

export default function ConnectAccount(props: Props) {
  const s = useConnection(props);
  if (!/^https?:\/\//i.test(props.url)) return null;
  return <section className="grid min-w-0 gap-3 rounded-md border border-line p-3">
    <h3 className="text-sm font-semibold">Connect and inspect · {props.protocol === 'mcp' ? 'MCP' : 'OpenAPI'}</h3>
    <p className="break-all font-mono text-xs text-muted">{props.url}</p>
    {props.onKey && <details><summary className="cursor-pointer text-xs">Save a new access token</summary><div className="mt-3 grid gap-2">
      <label className="grid gap-1"><span className="text-label font-medium text-muted">Credential name</span><Input value={s.name} disabled={s.busy} onChange={(e) => s.setName(e.target.value)} placeholder="netsuite-sandbox" autoComplete="off" /></label>
      <label className="grid gap-1"><span className="text-label font-medium text-muted">Bearer access token</span><Input type="password" value={s.secret} disabled={s.busy} onChange={(e) => s.setSecret(e.target.value)} autoComplete="new-password" /></label>
      <p className="text-xs text-muted">Encrypted in your key store. Only its name is saved with the world. Use an account-issued access token; automatic OAuth sign-in and refresh are not configured.</p>
    </div></details>}
    <p className="text-xs text-muted">{props.keyName ? `Credential: ${props.keyName}` : 'No stored credential selected; public discovery is available.'} This sends the selected credential only to the endpoint above and reads its advertised schemas.</p>
    <Button disabled={s.busy || (!!s.secret && !s.name.trim())} onClick={() => void s.connect()}>{s.busy ? 'Connecting…' : 'Connect and inspect'}</Button>
    {s.saved && <p className="text-xs">Credential saved as {s.saved}. Save the world to retain its reference.</p>}
    {s.error && <p role="alert" className="text-xs text-alarm">{s.error}</p>}
    {s.result && <DiscoveredOperations result={s.result} />}
  </section>;
}
