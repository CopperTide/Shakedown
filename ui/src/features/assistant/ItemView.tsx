// One item of the conversation.
import { useDeferredValue } from 'react';
import Markdown from '@/components/Markdown';
import type { Item, NoticeItem, PlanItem, ToolItem, UserItem } from '@/model/assistant';
import { Button } from '@/components/ui/button';
import { cn } from '@/lib/cn';
import ApprovalCard from './ApprovalCard';
import { retryHere } from './askHere';
import DelegateCard from './DelegateCard';
import { DELEGATE, hasSubagents } from './delegation';
import DiagnosisCard from './DiagnosisCard';
import EndLine from './EndLine';
import { switchesAfter } from './events';
import { unknownSinceAsked } from './external';
import FixResultCard from './FixResultCard';
import { asDiagnosis, asFixResult } from './results';
import Thinking from './Thinking';
import ToolCall from './ToolCall';
import { useAssistant, useBusy } from './useAssistant';

/** A question, and what the assistant took it to be about. */
export function Question({ text, seeing }: Pick<UserItem, 'text' | 'seeing'>) {
  return (
    <div className="mt-3 grid max-w-[88%] justify-items-end gap-1 self-end first:mt-0">
      <p className="rounded-xl rounded-br-sm bg-sunken px-3 py-2 text-sm break-words whitespace-pre-wrap">{text}</p>
      {seeing && <span className="text-2xs text-faint">About: {seeing}</span>}
    </div>
  );
}

const TIERS: Record<string, string> = { fast: 'Fast', main: 'Standard', deep: 'Deep' };
const READ_FIRST: Record<string, string> = { run: 'the run', notes: 'notes on the run', results: 'the results', docs: 'the docs' };

function Plan({ item }: { item: PlanItem }) {
  const read = item.read_first.map((r) => READ_FIRST[r] ?? r).join(', ');
  // The plan stays as it was chosen; after a switch it also says what the answer went on with.
  const switched = useAssistant((s) => switchesAfter(s.items, item.id).map((to) => `${TIERS[to.tier] ?? to.tier} · ${to.model}`).join(', then '));
  const model = switched ? `${item.model}, then ${switched}` : item.model;
  return (
    <p className="text-2xs text-faint" title={item.router ? `Chosen by ${item.router} in ${item.seconds.toFixed(1)} s` : undefined}>
      {[TIERS[item.tier] ?? item.tier, model, item.skill && `Skill: ${item.skill}`, read && `read first: ${read}`].filter(Boolean).join(' · ')}
    </p>
  );
}

/** The words of an answer. While they stream in, formatting them never holds up typing or scrolling. */
function Answer({ text }: { text: string }) {
  return <Markdown text={useDeferredValue(text)} appLinks className="min-w-0" />;
}

function NoticeLine({ item }: { item: NoticeItem }) {
  const busy = useBusy();
  // "Try again" sends the last question, so only the notices after it offer that.
  const isLast = useAssistant((s) => !s.items.some((i) => i.kind === 'user' && i.id > item.id));
  // Asking again could make a call whose outcome is unknown a second time: the person decides, by asking anew.
  const unsure = useAssistant((s) => unknownSinceAsked(s.items));
  return (
    <div className={cn('flex flex-wrap items-center gap-2 rounded-md px-3 py-2 text-xs', item.error ? 'bg-alarm-soft text-alarm' : 'bg-sunken text-muted')}>
      <span className="min-w-0 flex-1 break-words">{item.error && <span aria-hidden="true">⚠ </span>}{item.text}</span>
      {item.retry && isLast && (unsure
        ? <span className="basis-full text-muted">A call’s outcome is unknown, so it isn’t offered again. Check what it did, then ask.</span>
        : <Button size="sm" disabled={busy} onClick={() => { void retryHere(); }}>Try again</Button>)}
    </div>
  );
}

function Tool({ item }: { item: ToolItem }) {
  if (item.state === 'waiting' && item.approval) return <ApprovalCard tool={item} />;
  if (item.name === DELEGATE && hasSubagents(item)) return <DelegateCard tool={item} />;
  if (item.state === 'done') {
    const diagnosis = item.name === 'report_diagnosis' && asDiagnosis(item.result);
    if (diagnosis) return <DiagnosisCard d={diagnosis} />;
    const tested = item.name === 'test_fix' && asFixResult(item.result);
    if (tested) return <FixResultCard r={tested} />;
  }
  return <ToolCall tool={item} />;
}

/** `live`: the last item of an answer that still runs. */
export default function ItemView({ item, live }: { item: Item; live: boolean }) {
  switch (item.kind) {
    case 'user': return <Question text={item.text} seeing={item.seeing} />;
    case 'plan': return <Plan item={item} />;
    case 'thinking': return <Thinking item={item} live={live} />;
    case 'text': return item.text ? <Answer text={item.text} /> : null;
    case 'tool': return <Tool item={item} />;
    case 'notice': return <NoticeLine item={item} />;
    case 'end': return <EndLine item={item} />;
  }
}
