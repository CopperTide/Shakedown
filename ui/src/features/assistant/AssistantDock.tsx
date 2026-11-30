// Puts the assistant beside the app. On a wide window the panel is docked at the right and the page
// makes room; on a narrow one it covers the page. The page keeps its place in the tree, so opening
// and closing the panel never resets it.
import { type KeyboardEvent, type MouseEvent, type ReactNode, Suspense, lazy } from 'react';
import { ErrorState, LoadingState } from '@/components/ui/state';
import { cn } from '@/lib/cn';
import { SurfaceContext } from '@/lib/surface';
import { hasModifier } from '@/lib/keys';
import DockHandle from './DockHandle';
import { useDockWidth, useDocked } from './dockSize';
import HandsLayer from './hands/HandsLayer';
import { DOCK_PAGE } from './hands/look';
import { useHands } from './hands/useHands';
import { setPanelOpen, usePanelOpen } from './panelState';
import PanelBoundary from './PanelBoundary';
import { useScreenWatch } from './screen/useScreen';
import { NO_CAPTURE, SURFACE } from './surface';
import { useFocusBack, useFollowing, useOpeners, useRoom, useSheet } from './useDock';

const AssistantPanel = lazy(() => import('./AssistantPanel'));

/** Esc closes the panel unless something in it took the key (a menu, a dialog, a field). The page's own keys stay out of the panel. */
function onKeyDown(e: KeyboardEvent) {
  if (hasModifier(e)) return;
  e.stopPropagation();
  if (e.key === 'Escape' && !e.defaultPrevented && !e.nativeEvent.isComposing) setPanelOpen(false);
}

/** In a sheet, a link that opened a page in the app (the router took the click) shows that page. */
function onSheetClick(e: MouseEvent) {
  if (e.defaultPrevented && (e.target as Element).closest('a[href]')) setPanelOpen(false);
}

const retryPanel = (retry: () => void) =>
  <ErrorState className="m-4" error="The assistant couldn’t be shown." hint="The conversation is safe. Try again, or close and reopen the panel." onRetry={retry} />;

export default function AssistantDock({ children }: { children: ReactNode }) {
  const open = usePanelOpen();
  const docked = useDocked();
  const [width, setWidth] = useDockWidth();
  const isSheet = open && !docked;
  useOpeners();
  useFollowing();
  useScreenWatch();
  useFocusBack();
  useSheet(isSheet);
  useRoom(open && docked ? width : 0);
  useHands();
  return (
    <div className="flex min-h-screen">
      <div className="min-w-0 flex-1" inert={isSheet} {...{ [DOCK_PAGE]: '' }}>{children}</div>
      {/* What opens from here (hints, menus, tooltips) is on the assistant's surface too. */}
      <SurfaceContext value>
        <HandsLayer />
        {isSheet && <div {...SURFACE} aria-hidden="true" onClick={() => setPanelOpen(false)} className="fixed inset-0 z-40 bg-black/30" />}
        {open && (
          <aside key="assistant" tabIndex={-1} {...SURFACE} aria-label="Assistant" role={isSheet ? 'dialog' : undefined} aria-modal={isSheet || undefined} onKeyDown={onKeyDown} onClick={isSheet ? onSheetClick : undefined}
            style={docked ? { width } : undefined}
            className={cn(NO_CAPTURE, 'flex flex-col border-l border-line bg-surface outline-none', docked ? 'sticky top-0 h-dvh shrink-0' : 'fixed inset-y-0 right-0 z-50 w-[min(480px,100vw)] shadow-pop')}>
            {docked && <DockHandle key="handle" width={width} onWidth={setWidth} />}
            <Suspense key="panel" fallback={<LoadingState label="Opening the assistant…" />}><PanelBoundary fallback={retryPanel}><AssistantPanel /></PanelBoundary></Suspense>
          </aside>
        )}
      </SurfaceContext>
    </div>
  );
}
