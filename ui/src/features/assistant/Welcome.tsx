// An empty conversation: questions that fit the page, sent with one click, or why the assistant can't answer yet.
import { useSyncExternalStore } from 'react';
import { Link, useLocation } from 'react-router-dom';
import { ErrorState } from '@/components/ui/state';
import { onScreen, subscribeOnScreen } from '@/hooks/useOnScreen';
import type { AssistantStatus } from '@/model/assistant';
import { askHere } from './askHere';
import { suggestionsFor } from './screen/pages';
import { isPrivatePage } from './screen/privacy';
import { useScreenShared } from './screen/useScreen';
import { useBusy } from './useAssistant';
import { useStatus } from './useStatus';

/** Why it can't answer; a missing model or key is added on the models page. */
export function NotReady({ why }: Extract<AssistantStatus, { ready: false }>) {
  return (
    <div className="grid justify-items-start gap-1.5 rounded-md bg-sunken px-3 py-2.5 text-sm">
      <p className="break-words">{why}</p>
      {/\b(model|key)s?\b/i.test(why) && <Link to="/settings/models" className="text-accent underline-offset-2 hover:underline">Add a model key</Link>}
    </div>
  );
}

function Suggestions() {
  const { pathname, search } = useLocation();
  const details = useSyncExternalStore(subscribeOnScreen, onScreen);
  const shared = useScreenShared();
  const busy = useBusy();
  // Questions about "this" need the page to go along.
  const path = shared && !isPrivatePage(pathname) ? pathname + search : '';
  return (
    <ul className="grid justify-items-start gap-1.5">
      {suggestionsFor(path, details).map((text) => (
        <li key={text}>
          <button type="button" disabled={busy} onClick={() => { void askHere(text); }}
            className="rounded-lg border border-line bg-raised px-3 py-1.5 text-left text-sm hover:border-line-strong hover:bg-hover disabled:opacity-50">
            {text}
          </button>
        </li>
      ))}
    </ul>
  );
}

export default function Welcome() {
  const { data, error, reload } = useStatus();
  if (data?.ready === false) return <NotReady {...data} />;
  if (error && !data) return <ErrorState error={error} onRetry={reload} />;
  return (
    <div className="mt-auto grid gap-3 pb-1">
      <p className="text-sm text-muted">Ask about what you see, or say what to change.</p>
      {data && <Suggestions />}
    </div>
  );
}
