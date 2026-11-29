// Calls that only read, folded into one line once they are done.
import { Layers } from 'lucide-react';
import type { ToolItem } from '@/model/assistant';
import { Disclosure, useOpened } from './disclosure';
import type { Folded } from './rows';
import Thinking from './Thinking';
import ToolCall from './ToolCall';
import { groupTitle } from './toolTitles';

export default function ToolGroup({ items }: { items: Folded[] }) {
  // The first item opens on its own, so the group has an id that no item has.
  const [open, toggle] = useOpened(-items[0].id, items.map((i) => i.id));
  const calls = items.filter((i): i is ToolItem => i.kind === 'tool');
  return (
    <div className="min-w-0">
      <Disclosure open={open} onToggle={toggle} icon={<Layers aria-hidden="true" className="size-3.5 shrink-0 text-faint" />} title={groupTitle(calls)} />
      {open && (
        <div className="my-1 ml-1.5 grid gap-0.5 border-l border-line pl-3.5">
          {items.map((i) => (i.kind === 'tool' ? <ToolCall key={i.id} tool={i} /> : <Thinking key={i.id} item={i} live={false} />))}
        </div>
      )}
    </div>
  );
}
