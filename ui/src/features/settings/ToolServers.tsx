// Settings › Assistant › Tool servers: the MCP servers the assistant may use, each with where it
// is and whether a secret is saved. Add, change, test and delete; a delete asks first. Kept in
// shaked, never in a project file, so a project can't start programs or send data away.
import { Plus, TriangleAlert } from 'lucide-react';
import { useState } from 'react';
import { deleteServer, listServers, testServer } from '@/api/assistant';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Dialog, DialogActions, DialogContent } from '@/components/ui/dialog';
import { Tag } from '@/components/ui/status';
import { EmptyState, ErrorState, LoadingState } from '@/components/ui/state';
import { useQuery } from '@/hooks/useQuery';
import { errorMessage } from '@/lib/errors';
import { plural } from '@/lib/plural';
import type { SavedServer, ServerTest, ToolServer } from '@/model/assistant';
import ServerEditor from './ServerEditor';
import { addressOf } from './servers';

const HINT = 'Other tools for the assistant, from MCP servers you connect: a URL, or a program on this computer. '
  + 'The assistant asks you before every call of a tool, with the server, the tool and all it sends. '
  + 'Testing a server, or finding its tools, starts or contacts it without asking. '
  + 'They are kept in shaked, never in a project file. Secrets are kept like passwords and never shown again.';

type Tested = { busy: true } | { busy: false; result: ServerTest };

/** What a test found, as text: the tools, those left out, or why it couldn't connect. */
export function TestResult({ tested }: { tested: Tested }) {
  if (tested.busy) return <p role="status" className="text-xs text-muted">Connecting and listing its tools…</p>;
  const r = tested.result;
  if (!r.ok) return <p role="alert" className="text-xs break-words whitespace-pre-wrap text-alarm">It didn’t work: {r.error}</p>;
  const left = r.left_out ?? [];
  return (
    <div role="status" className="grid min-w-0 gap-1.5 text-xs">
      <p className="font-medium">Works: {plural(r.tools.length, 'tool')}</p>
      {r.tools.length > 0 && (
        <ul tabIndex={0} aria-label="Its tools" className="grid max-h-56 gap-1 overflow-auto rounded-md border border-line bg-sunken px-2.5 py-2">
          {r.tools.map((t) => (
            <li key={t.name} className="min-w-0 break-words"><span className="font-mono font-medium">{t.name}</span>{t.description && <span className="text-muted"> · {t.description}</span>}</li>
          ))}
        </ul>
      )}
      {left.length > 0 && (
        <div className="grid gap-0.5 text-warn">
          <p className="font-medium">Left out: {plural(left.length, 'tool')}</p>
          <ul className="grid gap-0.5">{left.map((l, i) => <li key={i} className="break-words">{l}</li>)}</ul>
        </div>
      )}
    </div>
  );
}

/** What shaked says may not work as meant in the saved settings. A warning, never in the way: it was saved. */
function Warnings({ name, warnings }: { name: string; warnings: string[] }) {
  return (
    <div role="status" className="grid min-w-0 gap-1 text-xs text-warn">
      <p className="flex items-center gap-1.5 font-medium"><TriangleAlert aria-hidden="true" className="size-3.5 shrink-0" />Saved with {plural(warnings.length, 'warning')}</p>
      {/* An argument quoted in one may be written right to left: the sentence stays left to right. */}
      <ul dir="ltr" aria-label={`Warnings about ${name}`} className="grid gap-0.5 pl-5">
        {warnings.map((w, i) => <li key={i} className="break-words">{w}</li>)}
      </ul>
    </div>
  );
}

/** shaked's warnings in an answer to a save; none from an older shaked. */
const warningsOf = (s: SavedServer) => (Array.isArray(s.warnings) ? s.warnings.filter((w) => typeof w === 'string' && w.trim()) : []);

function secretLine(s: ToolServer): string | null {
  if (!s.has_secret) return null;
  return s.transport === 'http' ? 'Secret saved' : `Variables saved: ${s.env.join(', ')}`;
}

function ServerRow({ s, tested, warnings, locked, onTest, onChange, onDelete }: {
  s: ToolServer; tested?: Tested; warnings?: string[]; locked: boolean; onTest: () => void; onChange: () => void; onDelete: () => void;
}) {
  const secret = secretLine(s);
  return (
    <li className="grid min-w-0 gap-2 px-[18px] py-3">
      <div className="flex min-w-0 flex-wrap items-start gap-x-3 gap-y-2">
        <div className="grid min-w-0 flex-1 basis-60 gap-0.5">
          <span className="flex flex-wrap items-baseline gap-x-2 gap-y-1">
            <span className="font-mono text-sm font-medium break-all">{s.name}</span>
            <Tag>{s.transport === 'http' ? 'URL' : 'Program'}</Tag>
            {secret && <Tag className="whitespace-normal break-all">{secret}</Tag>}
          </span>
          <code className="font-mono text-2xs break-all text-muted">{addressOf(s)}</code>
        </div>
        <div className="flex flex-wrap gap-1">
          <Button size="sm" variant="ghost" disabled={tested?.busy} onClick={onTest} aria-label={`Test ${s.name}`}>{tested?.busy ? 'Testing…' : 'Test'}</Button>
          <Button size="sm" variant="ghost" disabled={locked} onClick={onChange} aria-label={`Change ${s.name}`}>Change</Button>
          <Button size="sm" variant="ghost" disabled={locked} onClick={onDelete} aria-label={`Delete ${s.name}`}>Delete</Button>
        </div>
      </div>
      {warnings && <Warnings name={s.name} warnings={warnings} />}
      {tested && <TestResult tested={tested} />}
    </li>
  );
}

/** Asks before a delete; says why one didn't work. */
function DeleteDialog({ server, onClose, onDeleted }: { server: ToolServer | null; onClose: () => void; onDeleted: () => void }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const go = async () => {
    if (!server) return;
    setBusy(true);
    setError(null);
    try { await deleteServer(server.id); onDeleted(); } catch (e) { setError(errorMessage(e)); } finally { setBusy(false); }
  };
  const close = () => { setError(null); onClose(); };
  return (
    <Dialog open={!!server} onOpenChange={(open) => { if (!open) close(); }}>
      {server && (
        <DialogContent title={`Delete ${server.name}?`}>
          <div className="grid gap-2 px-4 py-3 text-sm">
            <p>The assistant can no longer use its tools.{server.has_secret ? ' Its saved secret is deleted with it.' : ''} This can’t be undone.</p>
            {error && <p role="alert" className="break-words text-alarm">{error}</p>}
          </div>
          <DialogActions onCancel={close} onGo={() => { void go(); }} disabled={busy} label={busy ? 'Deleting…' : 'Delete server'} danger />
        </DialogContent>
      )}
    </Dialog>
  );
}

/** Which server is being edited: `new` for one being added. */
type Editing = { id: string | 'new' } | null;

function useTests() {
  const [tests, setTests] = useState<Record<string, Tested>>({});
  const test = async (id: string) => {
    setTests((t) => ({ ...t, [id]: { busy: true } }));
    let result: ServerTest;
    try { result = await testServer(id); } catch (e) { result = { ok: false, error: errorMessage(e) }; }
    setTests((t) => ({ ...t, [id]: { busy: false, result } }));
  };
  /** A changed server's last test says nothing about it now. */
  const forget = (id: string) => setTests(({ [id]: _, ...rest }) => rest);
  return { tests, test, forget };
}

export default function ToolServers() {
  const list = useQuery('assistant-servers', listServers);
  const [editing, setEditing] = useState<Editing>(null);
  const [deleting, setDeleting] = useState<ToolServer | null>(null);
  const { tests, test, forget } = useTests();
  const [warned, setWarned] = useState<Record<string, string[]>>({});
  const servers = list.data?.servers;
  /** A save replaces the server's warnings with those of its answer. */
  const done = (saved: SavedServer | null) => {
    if (saved && editing) {
      forget(editing.id);
      const warnings = warningsOf(saved);
      setWarned(({ [editing.id]: _, ...rest }) => (warnings.length ? { ...rest, [saved.id]: warnings } : rest));
      void list.reload();
    }
    setEditing(null);
  };
  const deleted = (id: string) => { forget(id); setWarned(({ [id]: _, ...rest }) => rest); };
  const add = <Button size="sm" disabled={!!editing || !servers} onClick={() => setEditing({ id: 'new' })}><Plus aria-hidden="true" />Add a server</Button>;
  return (
    <Card title="Tool servers" hint={HINT} description={servers ? plural(servers.length, 'server') : undefined} actions={add}>
      {editing?.id === 'new' && <ServerEditor server={null} onDone={done} />}
      {list.error && !servers ? <ErrorState error={errorMessage(list.error)} onRetry={list.retry} className="m-4" />
        : !servers ? <LoadingState label="Loading the tool servers…" className="px-[18px] py-4" />
        : !servers.length ? (editing ? null : <EmptyState title="No tool servers yet." hint="Add one to give the assistant more tools, such as your issue tracker." />)
        : (
          <ul className="divide-y divide-line">
            {servers.map((s) => (editing?.id === s.id
              ? <li key={s.id}><ServerEditor server={s} onDone={done} /></li>
              : <ServerRow key={s.id} s={s} tested={tests[s.id]} warnings={warned[s.id]} locked={!!editing} onTest={() => { void test(s.id); }}
                  onChange={() => setEditing({ id: s.id })} onDelete={() => setDeleting(s)} />))}
          </ul>
        )}
      <DeleteDialog server={deleting} onClose={() => setDeleting(null)} onDeleted={() => { if (deleting) deleted(deleting.id); setDeleting(null); void list.reload(); }} />
    </Card>
  );
}
