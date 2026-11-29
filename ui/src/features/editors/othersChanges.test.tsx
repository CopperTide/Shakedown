// @vitest-environment jsdom
// An open editor takes over a change made elsewhere, but never over the person's own edits.
import { act, cleanup, renderHook, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { projectChanged } from '@/hooks/useProjectItems';
import { CHANGED_ELSEWHERE, useItemEditor } from './useItemEditor';

afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

/** An editor on a file; `revision` as tables keep one, undefined as in a folder project. */
async function editor(revision: number | undefined) {
  const file = { label: 'Before', revision };
  vi.stubGlobal('fetch', vi.fn(async (_url: string, init?: RequestInit) => {
    if (init?.method === 'PUT') file.label = (JSON.parse(String(init.body)) as { body: { label: string } }).body.label;
    return new Response(JSON.stringify({ id: 'solo', revision: file.revision, body: { label: file.label }, problems: [] }));
  }));
  const { result } = renderHook(() => useItemEditor<{ label: string }>('setups', 'solo'));
  await waitFor(() => expect(result.current.draft).toEqual({ label: 'Before' }));
  const settle = (what: () => void) => act(async () => { what(); await new Promise((r) => setTimeout(r, 10)); });
  const changeFile = () => settle(() => {
    file.label = 'After';
    if (file.revision) file.revision += 1;
    projectChanged();
  });
  return { result, changeFile, settle };
}

describe.each([['a folder project', undefined], ['a project with revisions', 1]])('in %s', (_name, revision) => {
  it('shows the new file when there are no edits', async () => {
    const { result, changeFile } = await editor(revision);
    await changeFile();
    expect(result.current).toMatchObject({ draft: { label: 'After' }, dirty: false, error: null });
  });

  it('keeps the person’s edits and warns; Discard loads the new file', async () => {
    const { result, changeFile } = await editor(revision);
    act(() => result.current.setDraft({ label: 'Mine' }));
    await changeFile();
    expect(result.current).toMatchObject({ draft: { label: 'Mine' }, error: { message: CHANGED_ELSEWHERE } });
    act(() => result.current.discard());
    expect(result.current).toMatchObject({ draft: { label: 'After' }, dirty: false, error: null });
  });

  it('its own save is not a change elsewhere', async () => {
    const { result, settle } = await editor(revision);
    act(() => result.current.setDraft({ label: 'Mine' }));
    await settle(() => { void result.current.save(); });
    expect(result.current).toMatchObject({ draft: { label: 'Mine' }, dirty: false, error: null });
  });
});
