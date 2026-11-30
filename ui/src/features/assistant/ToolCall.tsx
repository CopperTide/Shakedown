// A call in one line: what it is, how far it is, and a link to what it made. It opens to its input
// and result. Anything but a success says so in words.
import { AppWindow, Ban, Check, Eye, LoaderCircle, type LucideIcon, MousePointerClick, Pointer, Square, X } from 'lucide-react';
import { memo } from 'react';
import { asRecord } from '@/lib/record';
import { inApp } from '@/lib/url';
import type { ToolItem, ToolState } from '@/model/assistant';
import { Disclosure, useOpened } from './disclosure';
import { PageLink } from './PageLink';
import ToolDetails from './ToolDetails';
import { toolTitle } from './toolTitles';
import { seconds } from './usageText';

const WORDS: Partial<Record<ToolState, string>> = { failed: 'Failed', denied: 'You said no', stopped: 'Stopped' };

/** Calls on the page the person looks at show what they did with it once done. */
const ON_THE_PAGE: Record<string, LucideIcon> = { app_look: Eye, app_open: AppWindow, app_act: MousePointerClick, app_point: Pointer };

function StateIcon({ state, name }: { state: ToolState; name: string }) {
  const p = { 'aria-hidden': true, className: 'size-3.5 shrink-0 text-faint' } as const;
  const Done = Object.hasOwn(ON_THE_PAGE, name) ? ON_THE_PAGE[name] : Check;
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

export default memo(function ToolCall({ tool }: { tool: ToolItem }) {
  const [open, toggle] = useOpened(tool.id);
  const started = tool.state === 'done' && Object.hasOwn(STARTED, tool.name) ? inApp(asRecord(tool.result).page) : null;
  const took = tool.state === 'done' && (tool.seconds ?? 0) >= 1 ? seconds(tool.seconds ?? 0) : undefined;
  return (
    <div className="min-w-0">
      <Disclosure open={open} onToggle={toggle} icon={<StateIcon state={tool.state} name={tool.name} />} title={toolTitle(tool)} meta={WORDS[tool.state] ?? took} />
      {tool.state === 'running' && tool.progress && <p className="pl-5.5 text-2xs text-faint">{tool.progress}</p>}
      {started && <PageLink to={started} className="ml-5.5 text-xs">{STARTED[tool.name]}</PageLink>}
      {open && <ToolDetails tool={tool} />}
    </div>
  );
});
