// An editor's state: the item as saved, the draft being edited, and saving it back to its file.
import { type RefObject, useCallback, useEffect, useRef, useState } from 'react';
import { getItem, putItem } from '@/api/project';
import { projectChanged, useProjectChanged } from '@/hooks/useProjectItems';
import { errorMessage } from '@/lib/errors';
import type { Item, ItemKind } from '@/model/project';

export interface SaveError {
  message: string;
  /** The JSON pointer the project named, when it named one. */
  pointer?: string;
}

/** The pointer in a file error ("<file> at /a/0/b: message"), if any. */
export function pointerOf(message: string): string | undefined {
  return / at (\/[^:\s]*):/.exec(message)?.[1];
}

/** Whether the draft differs from what is saved. */
const isDirty = <B>(item: Item<B> | null, draft: B | null) => item != null && JSON.stringify(draft) !== JSON.stringify(item.body);

export const CHANGED_ELSEWHERE = 'This file was changed elsewhere, maybe by the assistant. Saving may replace that change. Discard loads it.';

/** The editor's own saves: how many it began, and whether one is under way. */
type OwnSaves = RefObject<{ begun: number; busy: boolean }>;

/**
 * Looks for a change made elsewhere (by the assistant, beside the editor) after the project
 * changed, and tells `changed`, with whether the person has edits. A folder project has no
 * revisions, so what is in the file counts too.
 */
function useChangesElsewhere<B>(kind: ItemKind, id: string, own: OwnSaves, item: Item<B> | null, draft: B | null, changed: (found: Item<B>, dirty: boolean) => void) {
  const latest = useRef({ item, draft, changed });
  latest.current = { item, draft, changed };
  useProjectChanged(useCallback(() => {
    const before = latest.current.item;
    const { begun, busy } = own.current;
    if (!before || busy) return; // Its own save tells everyone too.
    getItem<B>(kind, id).then((found) => {
      const now = latest.current;
      if (now.item !== before || own.current.begun !== begun) return; // It has saved or opened something meanwhile.
      if (found.revision !== before.revision || isDirty(before, found.body)) now.changed(found, isDirty(now.item, now.draft));
    }, () => {}); // It may have been deleted: what is on screen stays.
  }, [kind, id, own]));
}

export function useItemEditor<B>(kind: ItemKind, id: string) {
  const [item, setItem] = useState<Item<B> | null>(null);
  const [draft, setDraft] = useState<B | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<SaveError | null>(null);
  /** What the file holds now, when it was changed elsewhere during the person's edits. */
  const [newer, setNewer] = useState<Item<B> | null>(null);
  const show = useCallback((i: Item<B>) => { setItem(i); setDraft(i.body); setNewer(null); }, []);
  useEffect(() => {
    let live = true;
    getItem<B>(kind, id).then((i) => { if (live) show(i); }, (e) => live && setError({ message: errorMessage(e) }));
    return () => { live = false; };
  }, [kind, id, show]);
  const own = useRef({ begun: 0, busy: false });
  useChangesElsewhere(kind, id, own, item, draft, (found, dirty) => {
    if (dirty) { setNewer(found); setError({ message: CHANGED_ELSEWHERE }); } else show(found);
  });
  const save = useCallback(async () => {
    if (draft == null) return;
    setSaving(true);
    own.current = { begun: own.current.begun + 1, busy: true };
    try {
      const saved = await putItem<B>(kind, id, draft, true, item?.revision);
      if ('body' in saved) { show(saved); projectChanged(); }
      setError(null);
    } catch (e) {
      const message = errorMessage(e);
      setError({ message, pointer: pointerOf(message) });
    } finally {
      own.current.busy = false;
      setSaving(false);
    }
  }, [kind, id, draft, item?.revision, show]);
  const discard = useCallback(() => {
    if (newer) show(newer);
    else setDraft(item?.body ?? null);
    setError(null);
  }, [item, newer, show]);
  return { item, draft, setDraft, dirty: isDirty(item, draft), save, discard, saving, error, problems: item?.problems ?? [] };
}
