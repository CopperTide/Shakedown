// Conversations the person left while their answer was still running. They go on, and one may need
// a decision or change the project, so each is looked at now and then until its answer ends.
import { getSession } from '@/api/assistant';
import { ApiError } from '@/api/client';
import type { Item, UiRequest } from '@/model/assistant';
import { changedSomething, fromView, waitingIn } from './events';
import { mayChange } from './toolTitles';

/** `ui`: what its answer waits for a tab to do on its page. */
export interface Away { id: string; title: string; waiting: boolean; ui: UiRequest[] }

/** A conversation on the list, and its items when it was last seen. */
interface Watched { away: Away; items: Item[] }

const EVERY = 3000;

export class AwayWatch {
  private list: Watched[] = [];
  private timer: ReturnType<typeof setTimeout> | undefined;

  /** `listed` hears of a new list; `edited`, that an answer changed something in the project. */
  constructor(private readonly listed: (list: Away[]) => void, private readonly edited: () => void) {}

  /** Watches a conversation that had these items when the person left it. */
  add(away: Away, items: Item[]) {
    this.set([...this.list.filter((w) => w.away.id !== away.id), { away, items }]);
  }

  /** It was opened again, deleted, or its answer ended. */
  drop(id: string) {
    if (this.list.some((w) => w.away.id === id)) this.set(this.list.filter((w) => w.away.id !== id));
  }

  private set(list: Watched[]) {
    this.list = list;
    this.listed(list.map((w) => w.away));
    clearTimeout(this.timer);
    if (list.length) this.timer = setTimeout(() => { void this.look(); }, EVERY);
  }

  /** The conversation as it is now; null once its answer has ended or it is gone. */
  private async read(was: Watched): Promise<Watched | null> {
    try {
      const c = fromView(await getSession(was.away.id));
      if (changedSomething({ ...c, items: was.items }, c, mayChange)) this.edited();
      return c.running ? { away: { id: was.away.id, title: c.title, waiting: waitingIn(c) !== null, ui: c.ui }, items: c.items } : null;
    } catch (e) {
      return e instanceof ApiError && e.status === 404 ? null : was;
    }
  }

  private async look(): Promise<void> {
    const looked = this.list;
    const now = await Promise.all(looked.map((w) => this.read(w)));
    // One may have been opened or left meanwhile: only those still on the list change.
    this.set(this.list.flatMap((w) => {
      const at = looked.indexOf(w);
      return at < 0 ? [w] : now[at] ?? [];
    }));
  }
}
