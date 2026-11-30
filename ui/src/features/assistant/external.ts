// The calls to tool servers (MCP): what `tools_find` found, what a tool answered, and a call whose
// outcome is unknown. Everything a server says is shown as text, never as HTML or an image.
import { asRecord } from '@/lib/record';
import type { Item, ToolItem } from '@/model/assistant';

export const FIND = 'tools_find';
export const CALL = 'tools_call';

const str = (v: unknown) => (typeof v === 'string' ? v : '');
const strings = (v: unknown) => (Array.isArray(v) ? v.filter((x) => typeof x === 'string') : []);

/**
 * What a `tools_call` call is: the server and the tool (plain ASCII, as shaked checks). Its raw
 * arguments are never read here: invisible or lookalike characters in them could show something
 * other than what is sent, so they are drawn only as shaked escapes them (`argumentsOf`).
 */
export function callOf(input: unknown): { server: string; tool: string } {
  const i = asRecord(input);
  return { server: str(i.server), tool: str(i.tool) };
}

/** How shaked's fact with the arguments begins (`external.rs` `card`): read only for calls saved before the fields. */
export const SENDS = 'Sends these arguments: ';

/**
 * How shaked's third fact begins: the same arguments with every string strict, given only when
 * right-to-left letters could change the order in which the arguments read.
 */
export const STRICT = 'The same arguments with every right-to-left letter escaped: ';

/** What follows `start` in shaked's fact that begins with it; null without that fact. */
function factAfter(t: ToolItem, start: string): string | null {
  const fact = t.approval?.facts?.find((f) => f.startsWith(start));
  return fact === undefined ? null : fact.slice(start.length);
}

/**
 * The arguments of a call to a tool server as shaked escapes them, from their own field; for a call
 * saved before it, from shaked's fact. Null when shaked gave neither.
 */
export function argumentsOf(t: ToolItem): string | null {
  const given = t.approval?.arguments;
  return typeof given === 'string' ? given : factAfter(t, SENDS);
}

/** The same with every right-to-left letter escaped too; null when shaked gave none (no such letter, or a call saved before it). */
export function strictArgumentsOf(t: ToolItem): string | null {
  if (typeof t.approval?.arguments === 'string') return t.approval.strict_arguments ?? null;
  return factAfter(t, STRICT);
}

/** Whether a call may have done something though no answer says so: shaked marks it, and never makes it again by itself. */
export const outcomeUnknown = (t: ToolItem) => t.outcome === 'unknown';

/** Whether the answer since the last question has a call whose outcome is unknown: asking again may do it twice. */
export function unknownSinceAsked(items: Item[]): boolean {
  for (let i = items.length - 1; i >= 0; i--) {
    const item = items[i];
    if (item.kind === 'user') return false;
    if (item.kind === 'tool' && outcomeUnknown(item)) return true;
  }
  return false;
}

/** A tool's answer, or its own error: the server, the tool and the text. Null for anything else. */
export function answerOf(result: unknown): { server: string; tool: string; text: string } | null {
  const r = asRecord(result);
  return typeof r.text === 'string' ? { server: str(r.server), tool: str(r.tool), text: r.text } : null;
}

export interface FoundTool { server: string; tool: string; description: string; input: unknown }
export interface Found { tools: FoundTool[]; more: string[]; problems: { server: string; text: string }[]; none: string }

/** What a search for tools found; null when the result isn't one. */
export function foundOf(result: unknown): Found | null {
  const r = asRecord(result);
  if (!Array.isArray(r.tools)) return null;
  const tools = r.tools.map(asRecord).map((t) => ({ server: str(t.server), tool: str(t.tool), description: str(t.description), input: t.input }));
  const problems = (Array.isArray(r.problems) ? r.problems : []).map(asRecord).map((p) => ({
    server: str(p.server), text: str(p.error) || strings(p.left_out).join('\n'),
  }));
  return { tools, more: strings(r.more), problems, none: str(r.none) };
}
