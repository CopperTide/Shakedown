// `changes` to a team, by agent id, as lines a person can read and agree to.
import { asRecord } from '@/lib/record';

/** "resolver: add to prompt", with the text itself under it when it is long. */
export interface ChangeLine { agent: string; what: string; text?: string }

const say = (v: unknown) => (typeof v === 'string' ? v : JSON.stringify(v));
const isList = (v: unknown): v is unknown[] => Array.isArray(v);

/** One field's change; the unknown ones too: nothing a person agrees to is left out. */
function line(agent: string, field: string, v: unknown): ChangeLine {
  switch (field) {
    case 'add_to_prompt': return { agent, what: 'add to prompt', text: say(v) };
    case 'prompt': return { agent, what: 'replace the whole prompt with', text: say(v) };
    case 'read_only': return { agent, what: v ? 'can only read' : 'can write' };
    case 'tools': return { agent, what: isList(v) ? (v.length ? `tools → ${v.map(say).join(', ')}` : 'no tools') : `tools → ${say(v)}` };
    default: return { agent, what: `${field.replace(/_/g, ' ')} → ${say(v)}` };
  }
}

/** The lines of `changes`; none when it holds none. */
export function changeLines(changes: unknown): ChangeLine[] {
  return Object.entries(asRecord(changes)).flatMap(([agent, change]) =>
    Object.entries(asRecord(change)).filter(([, v]) => v != null).map(([field, v]) => line(agent, field, v)));
}
