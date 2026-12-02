import { formatValue } from './format';
import { Chip, TONE_TEXT } from './tones';
import { type KpisData, type KpisDef, asTone } from './types';
import { useZone } from './zone';

/**
 * A strip of figures in the file's order: the label small, the value large and toned. A tile is never narrower
 * than its value, so when the row runs out of room the tiles wrap onto another line instead of overlapping; the
 * hairlines between tiles are the strip's background showing through a 1px gap.
 */
export default function KpisPanel({ def, data }: { def: KpisDef; data: KpisData }) {
  const items = def.items ?? [];
  const zone = useZone();
  return (
    <div className="flex h-full min-w-0 flex-wrap items-stretch gap-px bg-line">
      {items.map((item, i) => {
        const got = data.items?.[i];
        const tone = asTone(got?.tone);
        const text = formatValue(got?.value, item.format, item.decimals, got?.chip, zone);
        return (
          <div key={`${i}-${item.label}`} className="flex min-w-[124px] max-w-full flex-auto flex-col justify-center gap-1 bg-surface px-3 py-2">
            <span className="truncate text-xs leading-4 font-medium text-muted" title={item.label}>{item.label}</span>
            {item.format === 'chip'
              ? <span className="py-1"><Chip tone={tone} className="text-xs leading-5" title={text}>{text}</Chip></span>
              : <span className={`truncate font-mono text-display leading-7 font-medium tracking-tight tabular-nums ${TONE_TEXT[tone]}`} title={text}>{text}</span>}
          </div>
        );
      })}
    </div>
  );
}
