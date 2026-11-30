// The calls to tool servers (MCP): what `tools_find` found, what a tool answered, and a call whose
// outcome is unknown. Everything a server says is shown as text, never as HTML or an image.
import { asRecord } from '@/lib/record';
import type { Item, ToolItem } from '@/model/assistant';

export const FIND = 'tools_find';
export const CALL = 'tools_call';

const str = (v: unknown) => (typeof v === 'string' ? v : '');
const strings = (v: unknown) => (Array.isArray(v) ? v.filter((x) => typeof x === 'string') : []);

/** What a `tools_call` call is: the server, the tool, and the arguments exactly as they are sent. */
export function callOf(input: unknown): { server: string; tool: string; arguments: unknown } {
  const i = asRecord(input);
  return { server: str(i.server), tool: str(i.tool), arguments: i.arguments };
}

/**
 * Whether a failed call may have been done: the connection was lost during it. shaked says so in its
 * error (`external.rs` `failed`), and never sends it again by itself.
 */
export const outcomeUnknown = (t: ToolItem) =>
  t.name === CALL && t.state === 'failed' && typeof t.result === 'string' && /^The connection to .+ was lost during the call/.test(t.result);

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
