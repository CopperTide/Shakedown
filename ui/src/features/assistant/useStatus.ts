import { status } from '@/api/assistant';
import { useQuery } from '@/hooks/useQuery';

const AGAIN = 5000;

/** Whether the assistant can answer; asked again when the panel opens, and while it can't (a key may just have been added). */
export const useStatus = () =>
  useQuery('assistant-status', status, { shared: true, fresh: true, keepOnError: true, poll: { ms: AGAIN, while: (s) => !s.ready } });
