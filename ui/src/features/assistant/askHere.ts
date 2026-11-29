// Asks with what the person sees. The selected text goes with one question: it is cleared once
// that question was taken, unless they have selected something else by then.
import type { Screen } from '@/model/assistant';
import { assistant } from './AssistantStore';
import { readScreen, screenWatch } from './screen/useScreen';

async function sent(how: (screen: Screen) => Promise<boolean>): Promise<void> {
  const selection = screenWatch.getSelection();
  const taken = await how(readScreen());
  if (taken && screenWatch.getSelection() === selection) screenWatch.clearSelection();
}

/** `fromComposer`: the text leaves the composer, and comes back if it can't be sent. */
export const askHere = (text: string, fromComposer = false) => sent((screen) => assistant.ask(text, screen, fromComposer));
export const retryHere = () => sent((screen) => assistant.retry(screen));
