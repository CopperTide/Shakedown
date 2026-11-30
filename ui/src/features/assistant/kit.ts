// The kit as shaked sends it, read field by field: one odd entry is left out, never the whole list.
// And the `/` that names a skill at the start of a question.
import { getKit } from '@/api/assistant';
import { asRecord } from '@/lib/record';
import type { Kit, KitAgent, KitProblem, KitSkill } from '@/model/assistant';

/** Whether the app shows subagents. shaked has the same switch; both go on together. */
export const SUBAGENTS: boolean = false;

const str = (v: unknown) => (typeof v === 'string' ? v : '');
const list = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);

function skillOf(v: unknown): KitSkill | null {
  const r = asRecord(v);
  return str(r.name) ? { name: str(r.name), description: str(r.description), from: str(r.from) } : null;
}

function agentOf(v: unknown): KitAgent | null {
  const skill = skillOf(v);
  const r = asRecord(v);
  return skill && { ...skill, tier: str(r.tier), tools: list(r.tools).filter((t) => typeof t === 'string') };
}

function problemOf(v: unknown): KitProblem | null {
  const r = asRecord(v);
  return str(r.path) || str(r.problem) ? { path: str(r.path), problem: str(r.problem) } : null;
}

const all = <T>(v: unknown, one: (v: unknown) => T | null): T[] => list(v).map(one).filter((x) => x !== null);

/** The kit in what `GET /api/assistant/kit` answered. */
export function kitOf(v: unknown): Kit {
  const r = asRecord(v);
  return { folder: str(r.folder) || null, skills: all(r.skills, skillOf), agents: all(r.agents, agentOf), problems: all(r.problems, problemOf) };
}

export const readKit = async () => kitOf(await getKit());

/**
 * Where a skill or a subagent is in the project (`assistant/skills/check-refunds/SKILL.md`, a
 * plugin's under `assistant/plugins/<plugin>/`); null for a built-in one, which ships with shaked.
 */
export function kitFile(kind: 'skill' | 'agent', item: KitSkill): string | null {
  const plugin = /^plugin (.+)$/.exec(item.from)?.[1];
  if (item.from !== 'project' && !plugin) return null;
  const name = plugin && item.name.startsWith(`${plugin}:`) ? item.name.slice(plugin.length + 1) : item.name;
  const file = kind === 'skill' ? `skills/${name}/SKILL.md` : `agents/${name}.md`;
  return `assistant/${plugin ? `plugins/${plugin}/` : ''}${file}`;
}

/** A skill's name: lowercase letters, digits and dashes, a plugin's after `plugin:`. */
const NAME_SO_FAR = /^[a-z0-9:-]*$/i;

/**
 * The part of a skill's name typed after a `/` that starts the question, or null when the text
 * isn't naming one: it doesn't start with `/`, it goes on after the name, or it is a path.
 */
export function slashQuery(draft: string): string | null {
  if (!draft.startsWith('/')) return null;
  const typed = draft.slice(1);
  return NAME_SO_FAR.test(typed) ? typed : null;
}

/** The skills whose name or description holds `query`: those whose name starts with it first, then by name. */
export function skillsMatching(skills: KitSkill[], query: string): KitSkill[] {
  const q = query.toLowerCase();
  const rank = (s: KitSkill) => (s.name.startsWith(q) ? 0 : s.name.includes(q) ? 1 : s.description.toLowerCase().includes(q) ? 2 : 3);
  return skills.filter((s) => rank(s) < 3).sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
}

/** What the question starts with once a skill is picked: its name and a space, ready for the rest. */
export const withSkill = (name: string) => `/${name} `;
