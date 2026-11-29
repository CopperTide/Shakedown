// What the assistant does for the whole app, whether the panel is open or not: its shortcut and
// event, following the conversation, watching the page, and giving the focus back.
import { useEffect, useRef } from 'react';
import { useLocation } from 'react-router-dom';
import { assistant } from './AssistantStore';
import { ASK_EVENT, giveFocusBack, isPanelOpen, setPanelOpen, togglePanel, usePanelOpen } from './panelState';

/** ⌘J opens and closes the panel; the event opens it, with a question to send if it names one. */
export function useOpeners() {
  useEffect(() => {
    const onAsk = (e: Event) => {
      const prompt = (e as CustomEvent<{ prompt?: string } | null>).detail?.prompt;
      if (prompt) assistant.setDraft(prompt);
      setPanelOpen(true);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() !== 'j' || !(e.metaKey || e.ctrlKey) || e.altKey || e.shiftKey || e.repeat) return;
      e.preventDefault();
      togglePanel();
    };
    window.addEventListener(ASK_EVENT, onAsk);
    window.addEventListener('keydown', onKey);
    return () => { window.removeEventListener(ASK_EVENT, onAsk); window.removeEventListener('keydown', onKey); };
  }, []);
}

/** Follows the conversation while the panel is open or an answer runs. */
export function useFollowing() {
  const open = usePanelOpen();
  useEffect(() => { assistant.show(open); }, [open]);
  useEffect(() => {
    if (!isPanelOpen()) void assistant.resume();
    document.addEventListener('visibilitychange', assistant.visibilityChanged);
    return () => document.removeEventListener('visibilitychange', assistant.visibilityChanged);
  }, []);
}

/** Closing the panel with the focus in it gives the focus back to where it was. */
export function useFocusBack() {
  const open = usePanelOpen();
  useEffect(() => { if (!open) giveFocusBack(); }, [open]);
}

/** What floats over the page (the save bar, toasts) keeps clear of a docked panel this wide. */
export function useRoom(width: number) {
  useEffect(() => { document.documentElement.style.setProperty('--dock', `${width}px`); }, [width]);
}

/**
 * A panel that covers the page closes when one of its links opens another page, and on Esc even
 * when nothing has the focus. Meanwhile the page doesn't scroll.
 */
export function useSheet(isSheet: boolean) {
  const { key } = useLocation();
  const shown = useRef(key);
  useEffect(() => {
    if (isSheet && shown.current !== key) setPanelOpen(false);
    shown.current = key;
  }, [isSheet, key]);
  useEffect(() => {
    if (!isSheet) return;
    const { overflow } = document.body.style;
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape' && !e.defaultPrevented && e.target === document.body) setPanelOpen(false); };
    document.body.style.overflow = 'hidden';
    window.addEventListener('keydown', onKey);
    return () => {
      document.body.style.overflow = overflow;
      window.removeEventListener('keydown', onKey);
    };
  }, [isSheet]);
}
