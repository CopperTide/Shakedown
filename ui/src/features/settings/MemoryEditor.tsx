// Settings › Assistant › Memory: what the assistant keeps for this project folder, edited with the
// save bar. A save that comes after another change is refused, and the newer text shows beside the
// person's until they pick one.
import { useEffect, useId, useState } from 'react';
import { getMemory, putMemory } from '@/api/assistant';
import { ApiError } from '@/api/client';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Textarea } from '@/components/ui/input';
import { SaveBar } from '@/components/ui/save-bar';
import { ErrorState, LoadingState } from '@/components/ui/state';
import { useQuery } from '@/hooks/useQuery';
import { cn } from '@/lib/cn';
import { errorMessage } from '@/lib/errors';
import type { Memory } from '@/model/assistant';
import { MAX_MEMORY, type MemoryEdit, bytesOf, editing, isDirty, keepMine, refusedFor, savedAs, takeNewer, tooLong } from './memory';

const HINT = 'What the assistant keeps for this project folder, such as your preferences. It reads it with every question. '
  + 'It is kept in shaked, never in a project file, and it can never approve anything for you.';

/** The editor's state, and saving it: a refusal for being too late brings the newer text to choose from. */
function useMemoryEdit(loaded: Memory | null) {
  const [edit, setEdit] = useState<MemoryEdit | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => { if (loaded) setEdit((e) => e ?? editing(loaded)); }, [loaded]);
  /** The draft as it is when the newer text arrives goes beside it: the person may have typed meanwhile. */
  const lateFor = async (e: MemoryEdit, refusal: string) => {
    try {
      const newer = await getMemory();
      if (newer.version === e.base.version) setError(refusal);
      else setEdit((now) => now && (refusedFor(now, newer) ?? now));
    } catch (err) {
      setError(`The memory changed since you opened it, and the newer text couldn’t be read: ${errorMessage(err)} Copy your text, then reload the page.`);
    }
  };
  const save = async () => {
    if (!edit) return;
    const why = tooLong(edit.draft);
    setError(why);
    if (why) return;
    setSaving(true);
    try {
      const sent = edit.draft;
      const saved = await putMemory(sent, edit.base.version);
      setEdit((now) => now && savedAs(now, sent, saved));
    } catch (err) {
      if (err instanceof ApiError && err.status === 409) await lateFor(edit, err.message);
      else setError(errorMessage(err));
    } finally {
      setSaving(false);
    }
  };
  const change = (f: (e: MemoryEdit) => MemoryEdit) => { setError(null); setEdit((e) => e && f(e)); };
  return { edit, saving, error, save, change };
}

/** How full it is, in the bytes the limit counts, and the version it was read at. */
function Counter({ id, edit }: { id: string; edit: MemoryEdit }) {
  const used = bytesOf(edit.draft);
  return (
    <p id={id} className="flex flex-wrap justify-between gap-x-4 text-2xs text-faint">
      <span className={cn(used > MAX_MEMORY && 'font-medium text-alarm')}>{used.toLocaleString('en-US')} of {MAX_MEMORY.toLocaleString('en-US')} bytes</span>
      <span>{edit.base.version ? `Version ${edit.base.version}` : 'Nothing kept yet'}</span>
    </p>
  );
}

/** The newer memory beside the person's, and the two ways on. */
function Newer({ newer, onKeep, onTake }: { newer: Memory; onKeep: () => void; onTake: () => void }) {
  return (
    <div className="grid min-w-0 content-start gap-1.5">
      <span className="text-xs font-medium">Saved meanwhile · version {newer.version}</span>
      <pre aria-label="The newer memory" className="max-h-64 min-h-20 overflow-auto rounded-md border border-line bg-sunken px-3 py-2 font-sans text-sm break-words whitespace-pre-wrap">
        {newer.text || <span className="text-faint">Empty</span>}
      </pre>
      <div className="flex flex-wrap gap-2">
        <Button size="sm" onClick={onKeep}>Keep mine</Button>
        <Button size="sm" variant="ghost" onClick={onTake}>Use the newer text</Button>
      </div>
    </div>
  );
}

function Editor({ edit, error, change }: Pick<ReturnType<typeof useMemoryEdit>, 'error' | 'change'> & { edit: MemoryEdit }) {
  const counter = useId();
  const { newer } = edit;
  return (
    <div className="grid gap-3 px-[18px] py-4">
      {newer && (
        <p role="alert" className="rounded-md border border-warn bg-warn-soft px-3 py-2 text-sm text-warn">
          The memory changed while you edited it, so nothing was saved. Keep yours and save it again, or use the newer text.
        </p>
      )}
      <div className={cn('grid min-w-0 gap-3', newer && 'md:grid-cols-2')}>
        <label className="grid min-w-0 content-start gap-1.5">
          <span className={cn('text-xs font-medium', !newer && 'sr-only')}>{newer ? 'Yours' : 'Memory'}</span>
          <Textarea rows={8} value={edit.draft} aria-describedby={counter} aria-invalid={bytesOf(edit.draft) > MAX_MEMORY}
            placeholder="For example: I prefer the cheapest model that passes. Call the order desk world “the desk”."
            className="min-h-40 resize-y font-sans text-sm" onChange={(e) => { const draft = e.target.value; change((m) => ({ ...m, draft })); }} />
          <Counter id={counter} edit={edit} />
        </label>
        {newer && <Newer newer={newer} onKeep={() => change(keepMine)} onTake={() => change(takeNewer)} />}
      </div>
      {error && <p role="alert" className="text-sm break-words text-alarm">{error}</p>}
    </div>
  );
}

export default function MemoryEditor() {
  const memory = useQuery('assistant-memory', getMemory);
  const { edit, saving, error, save, change } = useMemoryEdit(memory.data);
  const folder = memory.data?.folder;
  return (
    <Card title="Memory" hint={HINT} description={folder ? `For ${folder}` : undefined}>
      {memory.error && !memory.data ? <ErrorState error={errorMessage(memory.error)} onRetry={memory.retry} className="m-4" />
        : !edit ? <LoadingState label="Loading the memory…" className="px-[18px] py-4" />
        : !folder ? <p className="px-[18px] py-4 text-sm text-muted">No project folder is open. The memory is kept for a project folder: open one, then come back here.</p>
        : <Editor edit={edit} error={error} change={change} />}
      <SaveBar dirty={!!edit && !!folder && isDirty(edit)} summary="Unsaved changes to the memory" saving={saving}
        onSave={() => { void save(); }} onDiscard={() => change((e) => editing(e.newer ?? e.base))} />
    </Card>
  );
}
