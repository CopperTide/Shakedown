// Conversations the person left while their answer was still running. They go on, and one may need
// a decision, so each is looked at now and then until its answer ends.
import { getSession } from '@/api/assistant';
import { ApiError } from '@/api/client';
import { fromView, waitingIn } from './events';

export interface Away { id: string; title: string; waiting: boolean }

const EVERY = 3000;

export class AwayWatch {
  private list: Away[] = [];
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(private readonly changed: (list: Away[]) => void) {}

  add(away: Away) {
    this.set([...this.list.filter((a) => a.id !== away.id), away]);
  }

  /** It was opened again, deleted, or its answer ended. */
  drop(id: string) {
    if (this.list.some((a) => a.id === id)) this.set(this.list.filter((a) => a.id !== id));
  }

  private set(list: Away[]) {
    this.list = list;
    this.changed(list);
    clearTimeout(this.timer);
    if (list.length) this.timer = setTimeout(() => { void this.look(); }, EVERY);
  }

  private async look(): Promise<void> {
    const looked = this.list;
    const now = await Promise.all(looked.map(async (away): Promise<Away | null> => {
      try {
        const c = fromView(await getSession(away.id));
        return c.running ? { id: away.id, title: c.title, waiting: waitingIn(c) !== null } : null;
      } catch (e) {
        return e instanceof ApiError && e.status === 404 ? null : away;
      }
    }));
    // One may have been opened or left meanwhile: only those still on the list change.
    this.set(this.list.flatMap((a) => {
      const at = looked.indexOf(a);
      return at < 0 ? [a] : now[at] ?? [];
    }));
  }
}
