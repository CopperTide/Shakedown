// The end of an answer: one quiet line with its time, cost and share of cached prompt. It opens
// the details.
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import type { EndItem } from '@/model/assistant';
import { NO_CAPTURE, SURFACE } from './surface';
import { useAssistant } from './useAssistant';
import { costText, endLine, usageRows } from './usageText';

function Total() {
  const usage = useAssistant((s) => s.usage);
  if (!usage) return null;
  return (
    <div className="flex justify-between gap-3 border-t border-line pt-2">
      <dt>This conversation so far</dt><dd className="tabular-nums">{costText(usage)}</dd>
    </div>
  );
}

export default function EndLine({ item }: { item: EndItem }) {
  return (
    <Popover>
      <PopoverTrigger className="self-start rounded-sm text-2xs text-faint tabular-nums hover:text-fg" title="What this answer used">
        {endLine(item)}
      </PopoverTrigger>
      <PopoverContent {...SURFACE} aria-label="What this answer used" className={`${NO_CAPTURE} w-80 max-w-[calc(100vw-24px)] p-3 text-xs outline-none`}>
        <dl className="grid gap-1.5">
          {usageRows(item).map(([label, value]) => (
            <div key={label} className="flex justify-between gap-3"><dt className="text-muted">{label}</dt><dd className="text-right tabular-nums">{value}</dd></div>
          ))}
          <Total />
        </dl>
        {item.usage.unpriced_calls > 0 && <p className="pt-2 text-warn">Not all costs are known.</p>}
      </PopoverContent>
    </Popover>
  );
}
