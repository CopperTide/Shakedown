// Mounts this tab's hands for as long as the app is open: they follow the router, hear what the
// conversations wait for, and make room on a narrow window, where the panel covers the page.
import { useEffect, useLayoutEffect } from 'react';
import { useLocation, useNavigate } from 'react-router-dom';
import { stop } from '@/api/assistant';
import { type AssistantState, assistant } from '../AssistantStore';
import { isDocked } from '../dockSize';
import { isPanelOpen, setPanelOpen } from '../panelState';
import { isScreenShared } from '../screen/useScreen';
import { pathChanged } from './acting';
import { Hands, type Source } from './Hands';
import { guardLayers } from './layers';
import { getMarks, setMarks } from './marks';
import { TAB } from './tab';
import { forgetChanges, watchChanges } from './unsaved';
import { setNavigate, setPlace } from './where';

/** The panel's sheet closed for the work, and opens again after it. */
let reopen = false;

export const hands = new Hands(TAB, isScreenShared, {
  begin: () => {
    if (!isPanelOpen() || isDocked()) return false;
    reopen = true;
    setPanelOpen(false);
    return true;
  },
  end: () => {
    if (reopen) setPanelOpen(true);
    reopen = false;
  },
  stopAnswer: (session) => {
    if (assistant.get().id === session) void assistant.stop();
    else void stop(session).catch(() => {});
  },
});

/** The open conversation (what it waits for is unknown until it has been read), and those that run in the background. */
function sourcesOf(s: AssistantState): Source[] {
  const open = s.id ? [{ session: s.id, running: s.running, ui: s.loading ? null : s.ui }] : [];
  return [...open, ...s.away.map((a) => ({ session: a.id, running: true, ui: a.ui }))];
}

const heard = () => hands.update(sourcesOf(assistant.get()));

export function useHands(): void {
  const navigate = useNavigate();
  const { pathname, search } = useLocation();
  // Before the new page's own effects run, so that they know who opened it.
  useLayoutEffect(() => setPlace(pathname, search), [pathname, search]);
  // A new query is a new page to the pages that read it (which experiments, which run).
  useLayoutEffect(() => pathChanged(), [pathname, search]);
  useLayoutEffect(() => {
    forgetChanges();
    // A note that doesn't wait was about the page that was shown.
    if (getMarks().pointing?.wait === false) setMarks({ pointing: null });
  }, [pathname]);
  useEffect(() => {
    setNavigate((path) => { void navigate(path); });
    return () => setNavigate(null);
  }, [navigate]);
  useEffect(() => {
    const stops = [watchChanges(), guardLayers(), assistant.subscribe(heard)];
    heard();
    window.addEventListener('pagehide', hands.left);
    return () => {
      stops.forEach((s) => s());
      window.removeEventListener('pagehide', hands.left);
    };
  }, []);
}
