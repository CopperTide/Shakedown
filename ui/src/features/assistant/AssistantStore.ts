// The open conversation, outside React: it goes on while the panel is closed and the pages change.
// shaked holds the truth. This asks, decides and stops, and draws what the event stream says.
// The stream is open only while it is needed (the panel is open in a visible tab, or an answer is
// running), because a browser allows few connections to one server.
import * as api from '@/api/assistant';
import { ApiError } from '@/api/client';
import { projectChanged } from '@/hooks/useProjectItems';
import { errorMessage } from '@/lib/errors';
import type { AssistantEvent, Item, Screen } from '@/model/assistant';
import { type Away, AwayWatch } from './AwayWatch';
import { type Conversation, EMPTY, changedSomething, fromView, lastQuestion, reduce, waitingIn } from './events';
import { Follower } from './Follower';
import { TAB } from './hands/tab';
import { isScreenShared } from './screen/useScreen';
import { KEYS, recall, remember } from './storage';
import { mayChange } from './toolTitles';

interface Sending {
  text: string;
  /** The last item before it. */
  after: number;
  /** shaked took it. */
  taken?: boolean;
  /** Then the connection was lost. */
  cut?: boolean;
}

export interface AssistantState extends Conversation {
  /** The open conversation; null for a new one, made with its first question. */
  id: string | null;
  /** The conversation is being read for the first time. */
  loading: boolean;
  /** A question on its way: shown right away, until the stream has it. */
  sending: Sending | null;
  /** The person asked to stop; the answer hasn't ended yet. */
  stopping: boolean;
  /** Calls the person has just decided on, until the stream says so. */
  decided: ReadonlySet<number>;
  /** The connection is lost; the page catches up when it is back. */
  lost: boolean;
  /** Why the last thing the person tried didn't work. */
  error: string | null;
  draft: string;
  /** Other conversations whose answer still runs. */
  away: Away[];
  /** Counts the conversations opened: what belongs to an earlier one is dropped. */
  opened: number;
}

const FRESH: Omit<AssistantState, 'draft' | 'away' | 'opened'> =
  { ...EMPTY, id: null, loading: false, sending: null, stopping: false, decided: new Set(), lost: false, error: null };

export const GONE = 'That conversation no longer exists. This is a new one.';
export const LOST = 'Shakedown stopped before it could answer. Send your question again.';

/** Whether an answer is being worked on, or is about to be. */
export const isBusy = (s: AssistantState) => s.running || s.sending !== null;

/** `question` back in the composer, before anything typed since. */
const putBack = (question: string | undefined, draft: string) => [question, draft.trim()].filter(Boolean).join('\n\n');

const lastId = (c: Conversation) => c.items.at(-1)?.id ?? 0;

/** Calls `fn` with the next frame, or soon in a hidden tab, which has no frames. */
function soon(fn: () => void): () => void {
  if (typeof requestAnimationFrame === 'undefined' || document.hidden) {
    const id = setTimeout(fn, 100);
    return () => clearTimeout(id);
  }
  const id = requestAnimationFrame(fn);
  return () => cancelAnimationFrame(id);
}

export class AssistantStore {
  private state: AssistantState;
  private readonly readers = new Set<() => void>();
  private follower: Follower | null = null;
  private queue: AssistantEvent[] = [];
  private cancelFlush: (() => void) | null = null;
  private shown = false;
  private readonly away = new AwayWatch((away) => this.set({ away }), projectChanged);

  constructor() {
    const id = recall(KEYS.session);
    this.state = { ...FRESH, draft: '', away: [], opened: 0, id, loading: id !== null };
  }

  get = (): AssistantState => this.state;

  subscribe = (reader: () => void): (() => void) => {
    this.readers.add(reader);
    return () => { this.readers.delete(reader); };
  };

  private set(next: Partial<AssistantState>) {
    this.state = { ...this.state, ...next };
    this.readers.forEach((r) => r());
  }

  // ------------------------------------------------------------ following along

  /** Whether the panel is open. Starts following, or stops when nothing needs it. */
  show(open: boolean) {
    this.shown = open;
    this.follow();
  }

  /** The tab was hidden or shown again. */
  visibilityChanged = () => this.follow();

  /** After a reload with the panel closed: follows along if an answer is still running. */
  async resume(): Promise<void> {
    const { id } = this.state;
    if (!id || this.follower || !this.state.loading) return;
    const mine = this.state.opened;
    const view = await api.getSession(id).catch((e: unknown) => {
      if (mine === this.state.opened && e instanceof ApiError && e.status === 404) this.start(null);
      return null;
    });
    if (!view || mine !== this.state.opened || this.follower) return;
    this.set({ ...fromView(view), loading: false });
    this.follow();
  }

  private follow() {
    this.flush();
    const { id } = this.state;
    const needed = id !== null && (isBusy(this.state) || (this.shown && !document.hidden));
    if (!needed) this.unfollow();
    else if (this.follower?.id !== id) this.refollow();
  }

  /** What hasn't been drawn is dropped: the next connection begins with everything. */
  private unfollow() {
    this.cancelFlush?.();
    this.cancelFlush = null;
    this.queue = [];
    this.follower?.close();
    this.follower = null;
    if (this.state.lost) this.set({ lost: false });
  }

  /** A new connection, which begins with the whole conversation. */
  private refollow() {
    this.unfollow();
    const { id } = this.state;
    if (id === null) return;
    this.follower = new Follower(id, {
      event: (e) => { this.queue.push(e); this.cancelFlush ??= soon(this.flush); },
      lost: this.connectionLost,
      gone: () => {
        const draft = putBack(this.state.sending?.text, this.state.draft);
        this.start(null);
        this.away.drop(id);
        this.set({ error: GONE, draft });
      },
    });
  }

  private connectionLost = (lost: boolean) => {
    const { sending } = this.state;
    if (lost === this.state.lost) return;
    this.set({ lost, sending: lost && sending?.taken ? { ...sending, cut: true } : sending });
  };

  /** Draws the events that came since the last frame, all at once. */
  private flush = () => {
    this.cancelFlush?.();
    this.cancelFlush = null;
    const events = this.queue;
    this.queue = [];
    if (!events.length) return;
    const before: Conversation = this.state;
    const after = events.reduce(reduce, before);
    const first = this.state.loading;
    this.set({ ...after, ...this.settled(after, events.some((e) => e.type === 'session')), loading: false });
    if (!first && changedSomething(before, after, mayChange)) projectChanged();
    if (!isBusy(this.state)) this.follow();
  };

  /** A question that came through, or (`whole`: the stream just sent everything) that shaked lost when it stopped. */
  private delivered(c: Conversation, whole: boolean): Partial<AssistantState> {
    const { sending, draft } = this.state;
    // An answer stopped at once may have an end and nothing else.
    if (!sending || c.items.some((i) => (i.kind === 'user' || i.kind === 'end') && i.id > sending.after)) return { sending: null };
    return whole && sending.cut && !c.running ? { sending: null, error: LOST, draft: putBack(sending.text, draft) } : {};
  }

  /** What this page was waiting to hear, once the stream has said it. */
  private settled(c: Conversation, whole: boolean): Partial<AssistantState> {
    const { stopping, decided } = this.state;
    const waits = (id: number) => c.running && c.items.some((i) => i.id === id && i.kind === 'tool' && i.state === 'waiting');
    const left = [...decided].filter(waits);
    return { ...this.delivered(c, whole), stopping: stopping && c.running, decided: left.length === decided.size ? decided : new Set(left) };
  }

  // ------------------------------------------------------------ conversations

  /** Opens conversation `id`, or an empty one. What was typed stays; an answer that runs goes on. */
  start(id: string | null) {
    const left = this.state;
    if (id !== null && id === left.id) return;
    if (left.id !== null && left.running) this.away.add({ id: left.id, title: left.title, waiting: waitingIn(left) !== null, ui: left.ui }, left.items);
    if (id !== null) this.away.drop(id);
    this.unfollow();
    remember(KEYS.session, id);
    this.set({ ...FRESH, id, loading: id !== null, opened: left.opened + 1 });
    this.follow();
  }

  /** Deletes a conversation; an open one makes room for a new one. */
  async remove(id: string): Promise<void> {
    await api.deleteSession(id).catch((e: unknown) => {
      if (!(e instanceof ApiError && e.status === 404)) throw e;
    });
    if (this.state.id === id) this.start(null);
    this.away.drop(id);
  }

  // ------------------------------------------------------------ what the person does

  setDraft = (draft: string) => this.set({ draft });

  /** Puts `text` in the composer, before anything already written there. */
  addToDraft = (text: string) => this.set({ draft: putBack(text, this.state.draft) });

  clearError = () => { if (this.state.error) this.set({ error: null }); };

  /** The open conversation's id, making the conversation if it is new. */
  private async ensure(mine: number): Promise<string> {
    if (this.state.id) return this.state.id;
    const { id } = await api.createSession();
    if (mine === this.state.opened) {
      remember(KEYS.session, id);
      this.set({ id });
    }
    return id;
  }

  /** Asks in the open conversation. An empty one that shaked has forgotten (it restarted) is made again. */
  private async send(text: string, screen: Screen, mine: number): Promise<string> {
    const empty = !this.state.items.length;
    const id = await this.ensure(mine);
    this.follow();
    const shared = isScreenShared();
    try {
      await api.ask(id, text, screen, TAB, shared);
      return id;
    } catch (e) {
      if (!(empty && e instanceof ApiError && e.status === 404) || mine !== this.state.opened) throw e;
      this.unfollow();
      this.set({ id: null });
      const made = await this.ensure(mine);
      await api.ask(made, text, screen, TAB, shared);
      this.follow();
      return made;
    }
  }

  /**
   * Sends a question: shown at once. False when it wasn't taken, with the error in the state.
   * `keep` puts its text back in the composer then, before anything typed since.
   */
  async ask(text: string, screen: Screen, keep = false): Promise<boolean> {
    const question = text.trim();
    if (!question || isBusy(this.state) || this.state.loading) return false;
    const asked = this.state;
    const mine = asked.opened;
    this.set({ sending: { text: question, after: lastId(this.state) }, error: null, ...(keep ? { draft: '' } : {}) });
    try {
      const id = await this.send(question, screen, mine);
      this.watchIfLeft(id, asked.title || question, asked.items);
      const { sending } = this.state;
      if (mine === this.state.opened && sending) this.set({ sending: { ...sending, taken: true } });
      return true;
    } catch (e) {
      const draft = keep ? putBack(question, this.state.draft) : this.state.draft;
      if (mine !== this.state.opened) { this.set({ draft, error: errorMessage(e) }); return false; }
      this.set({ sending: null, error: errorMessage(e), draft });
      // Someone else may be asking here, in another tab: see what is going on.
      this.refresh();
      return false;
    }
  }

  /** When the person opened another chat while a question was sent: its answer may need them. */
  private watchIfLeft(id: string, title: string, items: Item[]) {
    const watched = id === this.state.id || this.state.away.some((a) => a.id === id);
    if (!watched) this.away.add({ id, title, waiting: false, ui: [] }, items);
  }

  /** Asks the last question again. */
  async retry(screen: Screen): Promise<boolean> {
    const last = lastQuestion(this.state);
    return last ? this.ask(last.text, screen) : false;
  }

  /** Passes on the decision on call `item`. Throws when it wasn't taken; the stream then says how things are. */
  async decide(item: number, allow: boolean, note?: string): Promise<void> {
    const { id, decided } = this.state;
    if (!id || decided.has(item)) return;
    const mine = this.state.opened;
    this.set({ decided: new Set(decided).add(item) });
    try {
      await api.decide(id, item, allow, note?.trim() || undefined);
    } catch (e) {
      if (mine !== this.state.opened) return;
      const settled = e instanceof ApiError && e.status === 409;
      if (!settled) this.set({ decided: new Set([...this.state.decided].filter((i) => i !== item)) });
      this.refresh();
      throw e;
    }
  }

  async stop(): Promise<void> {
    const { id, stopping } = this.state;
    if (!id || stopping || !this.state.running) return;
    const mine = this.state.opened;
    this.set({ stopping: true });
    try {
      await api.stop(id);
    } catch (e) {
      if (mine === this.state.opened) this.set({ stopping: false, error: errorMessage(e) });
    }
  }

  /** Reads the whole conversation again. */
  private refresh() {
    this.unfollow();
    this.follow();
  }
}

/** This page's assistant. */
export const assistant = new AssistantStore();
