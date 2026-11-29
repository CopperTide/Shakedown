// What the assistant sees, above the composer: in a word or two, then exactly what is sent, and
// the switch that turns it off.
import { Eye, EyeOff } from 'lucide-react';
import { useLocation } from 'react-router-dom';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Toggle } from '@/components/ui/toggle';
import { useNow } from '@/hooks/useNow';
import type { Screen } from '@/model/assistant';
import { pageLabel } from './screen/pages';
import { isPrivatePage } from './screen/privacy';
import { readScreen, shareScreen, useScreenShared } from './screen/useScreen';
import { NO_CAPTURE, SURFACE } from './surface';

const FIELDS: [keyof Screen, string][] = [
  ['path', 'Address'], ['title', 'Title'], ['details', 'Open or chosen'], ['selection', 'Selected text'],
  ['problems', 'Problems shown'], ['recent', 'What you just did'],
];

const linesOf = (v: string | string[]) => (Array.isArray(v) ? v : v ? [v] : []);

function Sent() {
  useNow(true); // Problems run out and the page moves on: read it again every second.
  const screen = readScreen();
  return (
    <dl aria-label="What is sent" className="grid gap-2 text-xs">
      {FIELDS.map(([field, label]) => {
        const lines = linesOf(screen[field]);
        return lines.length > 0 && (
          <div key={field} className="grid gap-0.5">
            <dt className="text-2xs text-faint">{label}</dt>
            {lines.map((l, i) => <dd key={i} className="max-h-32 overflow-auto break-words whitespace-pre-wrap">{l}</dd>)}
          </div>
        );
      })}
    </dl>
  );
}

export default function ScreenChip() {
  const { pathname, search } = useLocation();
  const shared = useScreenShared();
  const Icon = shared ? Eye : EyeOff;
  const label = shared ? pageLabel(pathname + search) : 'Page not shared';
  return (
    <Popover>
      <PopoverTrigger aria-label={shared ? `The assistant sees: ${label}` : label}
        className="inline-flex h-6 max-w-full min-w-0 items-center gap-1.5 rounded-full border border-line px-2 text-2xs text-muted hover:bg-hover hover:text-fg">
        <Icon aria-hidden="true" className="size-3 shrink-0" /><span className="truncate">{label}</span>
      </PopoverTrigger>
      <PopoverContent {...SURFACE} side="top" aria-label="What the assistant sees" className={`${NO_CAPTURE} grid w-80 max-w-[calc(100vw-24px)] gap-3 p-3`}>
        <Toggle checked={shared} onChange={shareScreen} label="Share this page with each question" />
        {shared
          ? <><Sent />{isPrivatePage(pathname) && <p className="text-2xs text-faint">This page is about keys, so nothing else on it is sent.</p>}</>
          : <p className="text-xs text-muted">Nothing about the page is sent.</p>}
      </PopoverContent>
    </Popover>
  );
}
