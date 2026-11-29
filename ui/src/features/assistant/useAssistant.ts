// The assistant's state, for a component that draws a part of it.
import { useSyncExternalStore } from 'react';
import { type AssistantState, assistant, isBusy } from './AssistantStore';

/** A part of the state: draws again only when that part changes. Pick values, not new objects. */
export const useAssistant = <T>(pick: (s: AssistantState) => T): T => useSyncExternalStore(assistant.subscribe, () => pick(assistant.get()));

export const useBusy = () => useAssistant(isBusy);
