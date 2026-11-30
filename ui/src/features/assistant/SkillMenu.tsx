// The skills to start a question with: `/` as the first character opens them above the field. They
// filter as the name is typed, and Enter or Tab fills in `/name `. The field stays a combobox that
// a screen reader follows. Closed, empty or broken, the menu leaves the keys alone, so Enter sends.
import { type KeyboardEvent, type ReactNode, type TextareaHTMLAttributes, useEffect, useId, useState } from 'react';
import { useQuery } from '@/hooks/useQuery';
import { cn } from '@/lib/cn';
import { plural } from '@/lib/plural';
import type { Kit, KitProblem, KitSkill } from '@/model/assistant';
import { assistant } from './AssistantStore';
import { readKit, skillsMatching, slashQuery, withSkill } from './kit';

/** The broken files named in the menu; the rest are counted. All are in Settings › Assistant. */
const PROBLEMS_SHOWN = 2;

type Shown = { state: 'closed' } | { state: 'loading' } | { state: 'failed' } | { state: 'list'; skills: KitSkill[]; problems: KitProblem[] };

/** What the menu shows for the draft. The kit is read again each time it opens, so a skill just saved is there. */
function useShown(query: string | null, dismissed: boolean): Shown {
  const kit = useQuery<Kit>(query !== null && !dismissed ? 'assistant-kit' : null, readKit);
  if (query === null || dismissed) return { state: 'closed' };
  if (kit.data) {
    const skills = skillsMatching(kit.data.skills, query);
    return skills.length ? { state: 'list', skills, problems: kit.data.problems } : { state: 'closed' };
  }
  return kit.error ? { state: 'failed' } : { state: 'loading' };
}

export interface SkillMenu {
  /** Handles a key meant for the menu; true when it did, and the field must do nothing more. */
  onKeyDown: (e: KeyboardEvent) => boolean;
  /** What the field says to a screen reader about the menu. */
  fieldProps: TextareaHTMLAttributes<HTMLTextAreaElement>;
  popup: ReactNode;
}

export function useSkillMenu(draft: string): SkillMenu {
  const query = slashQuery(draft);
  const [dismissed, setDismissed] = useState(false);
  if (dismissed && query === null) setDismissed(false);
  const [at, setAt] = useState({ query, index: 0 });
  const shown = useShown(query, dismissed);
  const id = useId();
  const skills = shown.state === 'list' ? shown.skills : [];
  const active = at.query === query ? Math.min(at.index, skills.length - 1) : 0;
  const optionId = (i: number) => `${id}-${i}`;
  const activeId = skills.length ? optionId(active) : undefined;
  useEffect(() => { if (activeId) document.getElementById(activeId)?.scrollIntoView?.({ block: 'nearest' }); }, [activeId]);
  // As typing does, picking clears the last error.
  const pick = (s: KitSkill) => { assistant.setDraft(withSkill(s.name)); assistant.clearError(); };
  const onKeyDown = (e: KeyboardEvent) => {
    if (shown.state === 'closed') return false;
    if (e.key === 'Escape') setDismissed(true);
    else if (!skills.length) return false;
    else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') setAt({ query, index: (active + (e.key === 'ArrowDown' ? 1 : -1) + skills.length) % skills.length });
    else if ((e.key === 'Enter' || e.key === 'Tab') && !e.shiftKey) pick(skills[active]);
    else return false;
    e.preventDefault();
    return true;
  };
  const fieldProps: SkillMenu['fieldProps'] = {
    role: 'combobox', 'aria-autocomplete': 'list', 'aria-haspopup': 'listbox', 'aria-expanded': skills.length > 0,
    'aria-controls': activeId && id, 'aria-activedescendant': activeId,
  };
  return { onKeyDown, fieldProps, popup: <Popup id={id} shown={shown} active={active} optionId={optionId} onPick={pick} /> };
}

function Popup({ id, shown, active, optionId, onPick }: { id: string; shown: Shown; active: number; optionId: (i: number) => string; onPick: (s: KitSkill) => void }) {
  const said = shown.state === 'list' ? `${plural(shown.skills.length, 'skill')}. Up and down to choose, Enter to fill in.` : '';
  return (
    <>
      <p role="status" className="sr-only">{said}</p>
      {shown.state !== 'closed' && (
        <div className="absolute inset-x-0 bottom-full z-10 mb-1 overflow-hidden rounded-lg border border-line bg-raised shadow-pop">
          {shown.state === 'loading' && <p className="px-3 py-2 text-xs text-faint">Loading skills…</p>}
          {shown.state === 'failed' && <p className="px-3 py-2 text-xs text-faint">Skills couldn’t be loaded. Your question still sends as written.</p>}
          {shown.state === 'list' && <>
            <ul id={id} role="listbox" aria-label="Skills" className="max-h-60 overflow-y-auto py-1">
              {shown.skills.map((s, i) => <Option key={s.name} id={optionId(i)} skill={s} active={i === active} onPick={onPick} />)}
            </ul>
            <Problems problems={shown.problems} />
          </>}
        </div>
      )}
    </>
  );
}

function Option({ id, skill, active, onPick }: { id: string; skill: KitSkill; active: boolean; onPick: (s: KitSkill) => void }) {
  return (
    // The field keeps the focus: a click picks without taking it.
    <li id={id} role="option" aria-selected={active} onMouseDown={(e) => e.preventDefault()} onClick={() => onPick(skill)}
      className={cn('grid cursor-pointer gap-0.5 px-3 py-1.5', active ? 'bg-hover' : 'hover:bg-hover')}>
      <span className="flex min-w-0 items-baseline gap-2">
        <span className="truncate font-mono text-xs font-medium text-fg">/{skill.name}</span>
        {skill.from && <span className="shrink-0 text-2xs text-faint">{skill.from}</span>}
      </span>
      {skill.description && <span className="line-clamp-2 text-2xs text-muted">{skill.description}</span>}
    </li>
  );
}

/** Files that were left out, quietly: they never break a question. */
function Problems({ problems }: { problems: KitProblem[] }) {
  if (!problems.length) return null;
  const more = problems.length - PROBLEMS_SHOWN;
  return (
    <div className="grid gap-0.5 border-t border-line px-3 py-1.5 text-2xs text-faint">
      <p>{plural(problems.length, 'file')} left out:</p>
      {problems.slice(0, PROBLEMS_SHOWN).map((p, i) => <p key={i} className="break-words"><span className="font-mono">{p.path}</span>: {p.problem}</p>)}
      {more > 0 && <p>and {more} more, listed in Settings › Assistant</p>}
    </div>
  );
}
