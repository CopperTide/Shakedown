// What the person decides on: exactly what would happen, the action itself as the button, and No
// with room to say what to do instead. Nothing is agreed to without a deliberate press.
import { CircleAlert } from 'lucide-react';
import { type KeyboardEvent, useId, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { errorMessage } from '@/lib/errors';
import type { ToolItem } from '@/model/assistant';
import { assistant } from './AssistantStore';
import { type Ask, askOf } from './approvals';
import ChangeList from './ChangeList';
import DiffView from './DiffView';
import { unsaved } from './hands/unsaved';
import { STRICT_TITLE, SentBox, StrictBox } from './ExternalResult';
import Readable from './Readable';
import { useAssistant } from './useAssistant';

/** Scrolls when it is long, so that the buttons under it stay in view. */
function What({ ask }: { ask: Ask }) {
  return (
    <div tabIndex={0} role="group" aria-label="What would happen" className="grid max-h-[45dvh] min-w-0 gap-2.5 overflow-y-auto px-3 py-2.5 -outline-offset-2">
      {ask.warning && <p role="alert" className="rounded-md bg-alarm-soft px-2 py-1.5 text-xs font-medium text-alarm">{ask.warning}</p>}
      {ask.facts.length > 0 && (
        // Steps on the page come numbered, in the order they are done; two may read the same.
        <ul dir="ltr" className="grid gap-1 text-xs break-words">{ask.facts.map((f, i) => <li key={i}>{f}</li>)}</ul>
      )}
      {ask.changes.map((c, i) => (
        <section key={i} className="grid min-w-0 gap-1">
          <h4 className="text-2xs font-medium text-faint">{c.name ?? 'Changes'}</h4>
          {c.lines.length ? <ChangeList lines={c.lines} /> : <p className="text-xs text-faint">No changes</p>}
        </section>
      ))}
      {ask.sends !== null && (
        // Whole, however long: it scrolls in its own box and is never cut. Plain text, left to right.
        <section dir="ltr" className="grid min-w-0 gap-1">
          <h4 className="text-2xs font-medium text-faint">Sends these arguments</h4>
          <SentBox sends={ask.sends} />
        </section>
      )}
      {ask.strict !== null && (
        <section dir="ltr" className="grid min-w-0 gap-1">
          <h4 className="text-2xs font-medium text-faint">{STRICT_TITLE}</h4>
          <StrictBox strict={ask.strict} />
        </section>
      )}
      {ask.diff && <DiffView diff={ask.diff} />}
      {ask.input && <Readable value={ask.input} label="What it would do" />}
    </div>
  );
}

/** Enter alone never agrees: a press meant for something else must not. Space and ⌘Enter do. */
function notOnEnter(e: KeyboardEvent) {
  if (e.key === 'Enter' && !e.metaKey && !e.ctrlKey) e.preventDefault();
}

interface Deciding { busy: boolean; decide: (allow: boolean, note?: string) => void }

/** No, and what to do instead. */
function SayNo({ busy, decide, onBack }: Deciding & { onBack: () => void }) {
  const [note, setNote] = useState('');
  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === 'Enter') { e.preventDefault(); decide(false, note); }
    if (e.key === 'Escape') { e.preventDefault(); onBack(); }
  };
  return (
    <div className="grid flex-1 gap-2">
      <label className="grid gap-1 text-xs">
        <span>What should it do instead? <span className="text-faint">Optional</span></span>
        <Input autoFocus value={note} disabled={busy} onChange={(e) => setNote(e.target.value)} onKeyDown={onKeyDown} />
      </label>
      <div className="flex gap-2">
        <Button size="sm" disabled={busy} onClick={() => decide(false, note)}>Say no</Button>
        <Button size="sm" variant="ghost" disabled={busy} onClick={onBack}>Back</Button>
      </div>
    </div>
  );
}

function Buttons({ ask, busy, decide }: Deciding & { ask: Ask }) {
  const [saying, setSaying] = useState(false);
  const help = useId();
  if (saying) return <SayNo busy={busy} decide={decide} onBack={() => setSaying(false)} />;
  // Without an action there is nothing the person could agree to with sight of it: only No.
  return (
    <>
      {ask.action !== null && (
        <Button size="sm" variant={ask.access === 'delete' ? 'danger' : 'primary'} disabled={busy} aria-describedby={help}
          onKeyDown={notOnEnter} onClick={() => decide(true)}>{ask.action}</Button>
      )}
      <Button size="sm" disabled={busy} onClick={() => setSaying(true)}>No</Button>
      {ask.action !== null && <span id={help} className="sr-only">Press Space to agree.</span>}
    </>
  );
}

export default function ApprovalCard({ tool }: { tool: ToolItem }) {
  const ask = askOf(tool, tool.approval?.access === 'app' && unsaved());
  const busy = useAssistant((s) => s.decided.has(tool.id));
  const [error, setError] = useState<string | null>(null);
  const title = useId();
  const card = useRef<HTMLElement>(null);
  if (!ask) return null;
  const decide = (allow: boolean, note?: string) => {
    setError(null);
    // The buttons are about to go: the conversation keeps the focus.
    card.current?.closest<HTMLElement>('[role="log"]')?.focus({ preventScroll: true });
    assistant.decide(tool.id, allow, note).catch((e: unknown) => setError(errorMessage(e)));
  };
  return (
    <section ref={card} data-waiting="" aria-labelledby={title} className="min-w-0 overflow-hidden rounded-lg border border-warn bg-surface shadow-panel">
      <header className="flex items-start gap-2 bg-warn-soft px-3 py-2">
        <CircleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-warn" />
        <div className="min-w-0">
          <p className="text-2xs font-medium text-warn">Needs your decision</p>
          <h3 id={title} className="text-sm font-semibold break-words">{ask.title}</h3>
        </div>
      </header>
      <What ask={ask} />
      {error && <p role="alert" className="px-3 pb-2 text-xs text-alarm">{error}</p>}
      <footer className="flex flex-wrap items-center gap-2 border-t border-line bg-sunken px-3 py-2">
        <Buttons ask={ask} busy={busy} decide={decide} />
      </footer>
    </section>
  );
}
