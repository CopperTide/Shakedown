// A call in one line: what it is, how far it is, and a link to what it made. It opens to its input
// and result. Anything but a success says so in words.
import {
  AppWindow, Ban, BookOpen, Check, CircleHelp, Eye, Film, FlaskConical, FolderOpen, Gauge, Globe, LoaderCircle, type LucideIcon,
  MousePointerClick, NotebookPen, PackageSearch, Pointer, Send, Square, Trash2, Users, X,
} from 'lucide-react';
import { memo } from 'react';
import { asRecord } from '@/lib/record';
import { inApp } from '@/lib/url';
import type { ToolItem, ToolState } from '@/model/assistant';
import { Disclosure, useOpened } from './disclosure';
import { outcomeUnknown } from './external';
import { isOperation } from './operations';
import { PageLink } from './PageLink';
import ToolDetails from './ToolDetails';
import { toolTitle } from './toolTitles';
import { seconds } from './usageText';

const WORDS: Partial<Record<ToolState, string>> = { failed: 'Failed', denied: 'You said no', stopped: 'Stopped' };

/**
 * Once done, calls on the page show what they did with it, the kit's what they did with skills,
 * and the core operations the part of the project they are about, as the app's navigation shows it.
 */
const DONE: Record<string, LucideIcon> = {
  app_look: Eye, app_open: AppWindow, app_act: MousePointerClick, app_point: Pointer,
  load_skill: BookOpen, kit_save: NotebookPen, kit_delete: Trash2, runs_control: Gauge,
  tools_find: PackageSearch, tools_call: Send,
};
const AREAS: Record<string, LucideIcon> = { worlds: Globe, scenarios: Film, setups: Users, experiments: FlaskConical, project: FolderOpen };

function doneIcon(name: string): LucideIcon {
  if (Object.hasOwn(DONE, name)) return DONE[name];
  const area = name.split('_')[0];
  return isOperation(name) && Object.hasOwn(AREAS, area) ? AREAS[area] : Check;
}

/** A call that may or may not have been done: neither a success nor a plain failure. */
const UNKNOWN = 'Outcome unknown';

function StateIcon({ state, name, unknown }: { state: ToolState; name: string; unknown: boolean }) {
  const p = { 'aria-hidden': true, className: 'size-3.5 shrink-0 text-faint' } as const;
  const Done = doneIcon(name);
  if (unknown) return <CircleHelp {...p} className="size-3.5 shrink-0 text-warn" />;
  switch (state) {
    case 'done': return <Done {...p} />;
    case 'failed': return <X {...p} className="size-3.5 shrink-0 text-alarm" />;
    case 'denied': return <Ban {...p} />;
    case 'stopped': return <Square {...p} />;
    default: return <LoaderCircle {...p} className="size-3.5 shrink-0 text-copper motion-safe:animate-spin" />;
  }
}

/** What runs, reruns and experiments that were started open on. */
const STARTED: Record<string, string> = { runs_start: 'Open the run', runs_fork: 'Open the rerun', experiments_start: 'Open the experiment' };

/** How it ended in a word, or how long a success took when that was a second or more. */
function metaOf(tool: ToolItem): string | undefined {
  if (Object.hasOwn(WORDS, tool.state)) return WORDS[tool.state];
  return tool.state === 'done' && (tool.seconds ?? 0) >= 1 ? seconds(tool.seconds ?? 0) : undefined;
}

export default memo(function ToolCall({ tool }: { tool: ToolItem }) {
  const [open, toggle] = useOpened(tool.id);
  const started = tool.state === 'done' && Object.hasOwn(STARTED, tool.name) ? inApp(asRecord(tool.result).page) : null;
  const unknown = outcomeUnknown(tool);
  return (
    <div className="min-w-0">
      <Disclosure open={open} onToggle={toggle} icon={<StateIcon state={tool.state} name={tool.name} unknown={unknown} />} title={toolTitle(tool)}
        meta={unknown ? UNKNOWN : metaOf(tool)} />
      {tool.state === 'running' && tool.progress && <p className="pl-5.5 text-2xs text-faint">{tool.progress}</p>}
      {started && <PageLink to={started} className="ml-5.5 text-xs">{STARTED[tool.name]}</PageLink>}
      {open && <ToolDetails tool={tool} />}
    </div>
  );
});
