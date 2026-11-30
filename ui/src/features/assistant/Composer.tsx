// Where the person writes: a field that grows, with what goes along above it. While an answer
// runs they can write the next question, and Send is Stop.
import { ArrowUp, Square, TextQuote, X } from 'lucide-react';
import { type KeyboardEvent, type RefObject, useEffect, useLayoutEffect, useRef } from 'react';
import { useLocation } from 'react-router-dom';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/input';
import { askHere } from './askHere';
import { assistant } from './AssistantStore';
import { onPanelChange, takeFocusRequest } from './panelState';
import ScreenChip from './ScreenChip';
import { useSkillMenu } from './SkillMenu';
import { isPrivatePage } from './screen/privacy';
import { screenWatch, useScreenShared, useSelectedText } from './screen/useScreen';
import { useAssistant, useBusy } from './useAssistant';
import { useStatus } from './useStatus';

const MAX_HEIGHT = 200;

/** Grows the field with its text, up to a limit; then it scrolls. */
function useGrowing(field: RefObject<HTMLTextAreaElement | null>, text: string) {
  useLayoutEffect(() => {
    const el = field.current;
    if (!el) return;
    el.style.height = 'auto';
    el.style.height = `${Math.min(el.scrollHeight + 2, MAX_HEIGHT)}px`;
  }, [field, text]);
}

/** Takes the focus when the person opens the panel, its cursor after what is written. */
function useFocusOnOpen(field: RefObject<HTMLTextAreaElement | null>) {
  useEffect(() => {
    const take = () => {
      const el = field.current;
      if (!el || !takeFocusRequest()) return;
      el.focus();
      el.setSelectionRange(el.value.length, el.value.length);
    };
    take();
    return onPanelChange(take);
  }, [field]);
}

function SelectedText() {
  const text = useSelectedText();
  const shared = useScreenShared();
  const { pathname } = useLocation();
  if (!text || !shared || isPrivatePage(pathname)) return null;
  return (
    <span className="inline-flex h-6 max-w-full min-w-0 items-center gap-1.5 rounded-full border border-line pl-2 text-2xs text-muted" title={text}>
      <TextQuote aria-hidden="true" className="size-3 shrink-0" />
      <span className="max-w-48 truncate"><span className="sr-only">Selected text: </span>{text}</span>
      <button type="button" aria-label="Leave out the selected text" onClick={screenWatch.clearSelection} className="rounded-full p-1 hover:text-fg"><X className="size-3" /></button>
    </span>
  );
}

/** Send, or Stop while an answer runs: one button, so the keyboard stays on it. */
function SendOrStop({ canSend, onSend }: { canSend: boolean; onSend: () => void }) {
  const busy = useBusy();
  const canStop = useAssistant((s) => s.running && !s.stopping);
  // The second click of a double click on Send lands on Stop.
  const onClick = (e: { detail: number }) => { if (!busy) onSend(); else if (e.detail < 2) void assistant.stop(); };
  return (
    <Button variant={busy ? 'default' : 'primary'} size="icon" className="absolute right-1.5 bottom-1.5 size-7 rounded-md"
      aria-label={busy ? 'Stop' : 'Send'} title={busy ? 'Stop the answer' : 'Send (Enter)'} disabled={busy ? !canStop : !canSend} onClick={onClick}>
      {busy ? <Square className="fill-current" /> : <ArrowUp />}
    </Button>
  );
}

/** Text an input method is still composing: its Enter picks a word and sends nothing. */
const isComposing = (e: KeyboardEvent) => e.nativeEvent.isComposing || e.keyCode === 229;

export default function Composer() {
  const field = useRef<HTMLTextAreaElement>(null);
  const draft = useAssistant((s) => s.draft);
  const error = useAssistant((s) => s.error);
  const lost = useAssistant((s) => s.lost);
  const loading = useAssistant((s) => s.loading);
  const isReady = useStatus().data?.ready !== false;
  const busy = useBusy();
  const canSend = !busy && !loading && isReady && draft.trim() !== '';
  useGrowing(field, draft);
  useFocusOnOpen(field);
  const skills = useSkillMenu(draft);
  const send = () => { if (canSend) void askHere(draft, true); };
  const onKeyDown = (e: KeyboardEvent) => {
    if (isComposing(e) || skills.onKeyDown(e)) return;
    if (e.key !== 'Enter' || e.shiftKey) return;
    e.preventDefault();
    send();
  };
  return (
    <div className="grid gap-2 border-t border-line p-3">
      {lost && <p role="status" className="text-2xs text-faint">Reconnecting…</p>}
      {error && <p role="alert" className="text-xs break-words text-alarm">{error}</p>}
      <div className="flex min-w-0 flex-wrap gap-1.5"><ScreenChip /><SelectedText /></div>
      <div className="relative">
        {skills.popup}
        <Textarea ref={field} rows={2} aria-label="Ask the assistant" placeholder="Ask, or type / for a skill" value={draft} {...skills.fieldProps}
          className="block resize-none py-2 pr-11 pl-3 font-sans text-sm" onChange={(e) => { assistant.setDraft(e.target.value); assistant.clearError(); }} onKeyDown={onKeyDown} />
        <SendOrStop canSend={canSend} onSend={send} />
      </div>
    </div>
  );
}
