// Editing the assistant's memory: the text as it was read, the person's draft, and, after a save
// that came too late, the newer text beside theirs. Neither is ever overwritten without their say.
import type { Memory } from '@/model/assistant';

/** The most memory one project folder has, in bytes (shaked's `MAX_MEMORY`). */
export const MAX_MEMORY = 4096;

const encoder = new TextEncoder();
/** How many bytes `text` takes: what the limit counts, not characters. */
export const bytesOf = (text: string) => encoder.encode(text).length;

/** Why `text` can't be saved, or null. */
export function tooLong(text: string): string | null {
  const over = bytesOf(text) - MAX_MEMORY;
  return over > 0 ? `The memory holds at most ${MAX_MEMORY.toLocaleString('en-US')} bytes. Shorten it by ${over.toLocaleString('en-US')}, then save.` : null;
}

/** `base`: the memory the draft was started from. `newer`: one saved meanwhile, shown until the person picks. */
export interface MemoryEdit { base: Memory; draft: string; newer: Memory | null }

export const editing = (memory: Memory): MemoryEdit => ({ base: memory, draft: memory.text, newer: null });

export const isDirty = (e: MemoryEdit) => e.draft !== e.base.text;

/** After a save of `sent` came back as `memory`: what was typed meanwhile stays, against the version saved. */
export const savedAs = (e: MemoryEdit, sent: string, memory: Memory): MemoryEdit =>
  (e.draft === sent ? editing(memory) : { base: memory, draft: e.draft, newer: null });

/**
 * After a save was refused as too late: `newer` is what is saved now. When it says what the draft
 * says, there is nothing to choose; when it is no newer, the refusal had another reason (null).
 */
export function refusedFor(e: MemoryEdit, newer: Memory): MemoryEdit | null {
  if (newer.version === e.base.version) return null;
  return newer.text === e.draft ? editing(newer) : { ...e, newer };
}

/** Goes on with the draft against the newer memory: the next save replaces it, as the person chose. */
export const keepMine = (e: MemoryEdit): MemoryEdit => (e.newer ? { base: e.newer, draft: e.draft, newer: null } : e);

/** Drops the draft for the newer memory. */
export const takeNewer = (e: MemoryEdit): MemoryEdit => (e.newer ? editing(e.newer) : e);
