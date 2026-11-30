import { useState } from 'react';
import { Input } from '@/components/ui/input';
import { Button } from '@/components/ui/button';

export function netsuiteMetadata(account: string): string | null {
  const id = account.trim().toLowerCase().replaceAll('_', '-');
  return /^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(id) ? `https://${id}.suitetalk.api.netsuite.com/services/rest/record/v1/metadata-catalog?select=customer,salesorder` : null;
}

const GUIDANCE: Record<string, string> = {
  'oracle-fusion': 'Use an OpenAPI JSON schema endpoint supplied by your Oracle Fusion environment, or import its schema below. Use a bearer access token issued for that environment.',
  'sap-s4hana': 'Use the OpenAPI JSON definition for your enabled SAP API, or an MCP endpoint. OData XML metadata is not an OpenAPI document. Use an access token issued by your SAP authorization service.',
  'zip': 'Zip API documentation is available inside your authenticated Zip account. Obtain the endpoint and authentication requirements there. Use OpenAPI or MCP discovery only when your account provides a compatible endpoint; a native Zip adapter is not installed.',
};

export default function VendorConnectionHelp({ product, onUrl }: { product?: string; onUrl: (url: string) => void }) {
  const [account, setAccount] = useState('');
  if (product === 'oracle-netsuite') return <div className="grid gap-2 rounded border border-line p-3 text-xs">
    <label className="grid gap-1"><span className="text-label font-medium text-muted">NetSuite account ID</span><Input placeholder="1234567_SB1" value={account} onChange={(e) => setAccount(e.target.value)} /></label>
    <Button size="sm" disabled={!netsuiteMetadata(account)} onClick={() => onUrl(netsuiteMetadata(account)!)}>Use NetSuite metadata endpoint</Button>
    <p className="text-muted">Starts with customers and sales orders. Enable REST Web Services and use an OAuth 2.0 bearer access token with the required record permissions.</p>
  </div>;
  return product && GUIDANCE[product] ? <p className="text-xs text-muted">{GUIDANCE[product]}</p> : null;
}
