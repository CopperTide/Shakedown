import { useState } from 'react';
import { Input } from '@/components/ui/input';
import type { Discovery } from '@/api/connectors';

export default function DiscoveredOperations({ result }: { result: Discovery }) {
  const [query, setQuery] = useState('');
  const visible = result.operations.filter((o) => `${o.name} ${o.description}`.toLowerCase().includes(query.toLowerCase()));
  return <div className="grid min-w-0 gap-3">
    <p role="status" className="text-sm">Endpoint reached · {result.operations.length} advertised operations</p>
    <p className="text-xs text-muted">{result.scope}</p>
    <Input aria-label="Search discovered operations" placeholder="Find an operation…" value={query} onChange={(e) => setQuery(e.target.value)} />
    <div className="max-h-80 overflow-auto" tabIndex={0}>{visible.map((op, i) => <details key={`${op.name}-${i}`} className="border-t border-line py-2"><summary className="cursor-pointer break-all font-mono text-xs">{op.name}</summary><p className="my-2 text-xs">{op.description}</p><pre className="max-h-60 overflow-auto bg-sunken p-2 text-xs">{JSON.stringify(op.schema, null, 2)}</pre></details>)}{!visible.length && <p className="text-xs text-muted">No matching operations.</p>}</div>
    {result.schema_context != null && <details><summary className="cursor-pointer text-xs">Shared schemas and authentication requirements</summary><pre className="max-h-60 overflow-auto bg-sunken p-2 text-xs">{JSON.stringify(result.schema_context, null, 2)}</pre></details>}
    <p className="text-xs text-muted">Checked {new Date(result.checked_at).toLocaleString()}</p>
  </div>;
}
