// Adding or changing one tool server. Before it is saved, the form says what the server may do,
// and what a save would remove. A save that comes after another change is refused, and the newer
// settings show beside the person's until they pick.
import { type FormEvent, useState } from 'react';
import { addServer, changeServer, listServers } from '@/api/assistant';
import { ApiError } from '@/api/client';
import { Button } from '@/components/ui/button';
import { Field, Input, Textarea } from '@/components/ui/input';
import { Segmented } from '@/components/ui/segmented';
import { useUnsaved } from '@/hooks/useOnScreen';
import { cn } from '@/lib/cn';
import { errorMessage } from '@/lib/errors';
import type { SavedServer, ToolServer, Transport } from '@/model/assistant';
import { EnvField, SecretField, ServerSummary } from './ServerFields';
import {
  type ServerDraft, type ServerEdit, asNew, bodyOf, clearedBySave, commandLine, editing, isDirty, keepMine, movesAway,
  parseArgs, problemOf, refusedFor, takeNewer,
} from './servers';

const KINDS: readonly { id: Transport; label: string }[] = [{ id: 'http', label: 'URL (HTTP)' }, { id: 'stdio', label: 'Program (stdio)' }];

/** What each kind of server may do, said before it is added. */
export const MAY_DO: Record<Transport, string> = {
  http: 'A URL server gets whatever the assistant sends it: you see each call and all its arguments first, and it runs only if you agree. Its answers go to the model.',
  stdio: 'A program runs on this computer with your access: it can read and change your files and use the network. Add only programs you trust. It gets the variables below, never shaked’s own keys.',
};

/** The form's state, and saving it: a refusal for being too late brings the newer settings to choose from. */
function useServerEdit(start: ToolServer | null, onSaved: (saved: SavedServer) => void) {
  const [edit, setEdit] = useState<ServerEdit>(() => editing(start));
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [gone, setGone] = useState(false);
  const lateFor = async (base: ToolServer, refusal: string) => {
    try {
      const { servers } = await listServers();
      const now = servers.find((s) => s.id === base.id);
      const next = refusedFor({ base, draft: edit.draft, newer: null }, now);
      if (next === 'gone') setGone(true);
      else if (next === null) setError(refusal);
      else setEdit((e) => ({ ...e, base: next.base, newer: next.newer }));
    } catch (err) {
      setError(`This server changed since you opened it, and the newer settings couldn’t be read: ${errorMessage(err)} Cancel, then change it again.`);
    }
  };
  const save = async () => {
    const why = problemOf(edit.draft);
    setError(why);
    if (why) return;
    setSaving(true);
    try {
      onSaved(edit.base ? await changeServer(edit.base.id, bodyOf(edit)) : await addServer(bodyOf(edit)));
    } catch (err) {
      const status = err instanceof ApiError ? err.status : 0;
      if (edit.base && status === 409) await lateFor(edit.base, errorMessage(err));
      else if (edit.base && status === 404) setGone(true);
      else setError(errorMessage(err));
    } finally {
      setSaving(false);
    }
  };
  const change = (f: (e: ServerEdit) => ServerEdit) => { setError(null); setEdit(f); };
  const restart = () => { setGone(false); change(asNew); };
  return { edit, saving, error, gone, save, change, restart };
}

type SetDraft = (p: Partial<ServerDraft>) => void;

function HttpFields({ edit, set }: { edit: ServerEdit; set: SetDraft }) {
  const { draft, base } = edit;
  return (
    <>
      <Field label="URL" hint="Its streamable HTTP address. Shown in each call you are asked about.">
        <Input type="url" inputMode="url" autoComplete="off" spellCheck={false} value={draft.url} placeholder="https://mcp.example.com/mcp" onChange={(e) => set({ url: e.target.value })} />
      </Field>
      <Field label="Header for the secret" hint="Most servers read Authorization. Some name another, such as X-Api-Key.">
        <Input autoComplete="off" spellCheck={false} value={draft.header} placeholder="Authorization" onChange={(e) => set({ header: e.target.value })} />
      </Field>
      <SecretField value={draft.secret} saved={!!base?.has_secret && base.transport === 'http'} header={draft.header} onChange={(secret) => set({ secret })} />
    </>
  );
}

function StdioFields({ edit, set }: { edit: ServerEdit; set: SetDraft }) {
  const { draft, base } = edit;
  const args = parseArgs(draft.args);
  return (
    <>
      <Field label="Command" hint="The program to start, such as npx, uvx or a full path. It is started when the assistant first uses it.">
        <Input autoComplete="off" spellCheck={false} className="font-mono text-xs" value={draft.command} placeholder="npx" onChange={(e) => set({ command: e.target.value })} />
      </Field>
      <Field label="Arguments" hint="One argument a line, exactly as the program gets it: spaces inside a line stay in that argument. Spaces at either end and empty lines are dropped.">
        <Textarea rows={Math.min(8, Math.max(3, args.length + 1))} autoComplete="off" spellCheck={false} value={draft.args}
          placeholder={'-y\n@scope/server-files\n/home/me/notes'} onChange={(e) => set({ args: e.target.value })} />
      </Field>
      {draft.command.trim() && (
        <p className="grid gap-0.5 text-2xs text-faint">
          <span>Runs as ({args.length === 1 ? '1 argument' : `${args.length} arguments`}):</span>
          <code aria-label="Command line" className="font-mono text-xs break-all text-fg">{commandLine(draft.command, args)}</code>
        </p>
      )}
      <EnvField rows={draft.env} moved={movesAway(base, draft)} onChange={(env) => set({ env })} />
    </>
  );
}

function Conflict({ newer, change }: { newer: ToolServer; change: (f: (e: ServerEdit) => ServerEdit) => void }) {
  return (
    <div className="grid min-w-0 content-start gap-1.5">
      <span className="text-xs font-medium">Saved meanwhile · version {newer.version}</span>
      <div aria-label="The newer settings"><ServerSummary s={newer} /></div>
      <div className="flex flex-wrap gap-2">
        <Button size="sm" onClick={() => change(keepMine)}>Keep mine</Button>
        <Button size="sm" variant="ghost" onClick={() => change(takeNewer)}>Use the newer settings</Button>
      </div>
    </div>
  );
}

const alertBox = 'rounded-md border px-3 py-2 text-sm';

function Notes({ edit, gone, error, restart }: { edit: ServerEdit; gone: boolean; error: string | null; restart: () => void }) {
  const cleared = clearedBySave(edit);
  return (
    <>
      {cleared && <p role="status" className={cn(alertBox, 'border-warn bg-warn-soft text-warn')}>{cleared}</p>}
      {gone && (
        <div role="alert" className={cn(alertBox, 'flex flex-wrap items-center gap-2 border-alarm bg-alarm-soft text-alarm')}>
          <span className="min-w-0 flex-1">This server was deleted meanwhile, so nothing was saved.</span>
          <Button size="sm" onClick={restart}>Add it as a new server</Button>
        </div>
      )}
      {error && <p role="alert" className="text-sm break-words text-alarm">{error}</p>}
    </>
  );
}

/** `onDone` gets what shaked kept, with its warnings, or null when nothing was saved. */
export default function ServerEditor({ server, onDone }: { server: ToolServer | null; onDone: (saved: SavedServer | null) => void }) {
  const { edit, saving, error, gone, save, change, restart } = useServerEdit(server, onDone);
  useUnsaved(isDirty(edit));
  const { draft, newer, base } = edit;
  const set: SetDraft = (p) => change((e) => ({ ...e, draft: { ...e.draft, ...p } }));
  const submit = (e: FormEvent) => { e.preventDefault(); if (!newer && !gone) void save(); };
  return (
    <form aria-label={base ? `Change ${base.name}` : 'Add a tool server'} onSubmit={submit} className="grid min-w-0 gap-3 px-[18px] py-4">
      {newer && (
        <p role="alert" className={cn(alertBox, 'border-warn bg-warn-soft text-warn')}>
          This server was changed while you edited it, so nothing was saved. Keep yours and save again, or use the newer settings.
        </p>
      )}
      <div className={cn('grid min-w-0 gap-4', newer && 'md:grid-cols-2')}>
        <fieldset disabled={saving} className="grid min-w-0 content-start gap-3">
          {newer && <legend className="mb-1 text-xs font-medium">Yours</legend>}
          <Segmented label="Kind" value={draft.transport} options={KINDS} onChange={(transport) => set({ transport })} />
          <p className="rounded-md bg-sunken px-3 py-2 text-xs text-muted">{MAY_DO[draft.transport]}</p>
          <Field label="Name" hint="How the assistant names it, such as github. Lowercase letters, digits and dashes.">
            <Input autoComplete="off" spellCheck={false} value={draft.name} placeholder="github" onChange={(e) => set({ name: e.target.value })} />
          </Field>
          {draft.transport === 'http' ? <HttpFields edit={edit} set={set} /> : <StdioFields edit={edit} set={set} />}
        </fieldset>
        {newer && <Conflict newer={newer} change={change} />}
      </div>
      <Notes edit={edit} gone={gone} error={error} restart={restart} />
      <div className="flex flex-wrap gap-2">
        <Button type="submit" variant="primary" disabled={saving || !!newer || gone}>{saving ? 'Saving…' : base ? 'Save changes' : 'Add server'}</Button>
        <Button disabled={saving} onClick={() => onDone(null)}>Cancel</Button>
      </div>
    </form>
  );
}
