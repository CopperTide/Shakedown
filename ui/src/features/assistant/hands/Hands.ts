// This tab's hands. It hears what answers wait for it to do (the `ui` list of the open
// conversation and of those that run in the background), takes each request once, does it, and
// sends what came of it until shaked has it. One request at a time, and each at most once: a take
// that is lost is never tried again.
import { sendUiResult, takeUi } from '@/api/assistant';
import { ApiError } from '@/api/client';
import { asRecord } from '@/lib/record';
import type { UiDo, UiRequest, UiResult, UiTake } from '@/model/assistant';
import { STOPPED } from './act';
import { getMarks, setMarks } from './marks';
import { UNKNOWN, perform } from './perform';
import { settle } from './settle';

export const RESULT_FIRST_WAIT = 500;
export const RESULT_LONGEST_WAIT = 8000;
/** Longer than shaked waits for any result, a note that waits for Next aside. */
export const RESULT_FOR = 2 * 60_000;
/** Sent with `done` when it is known how many steps were done. */
export const LEFT = 'The page was closed or reloaded before it finished. Look before you do anything else.';
export const BUSY = 'This tab is showing the person a note from another conversation and waits for them to press Next. '
  + 'Nothing was done. Ask again once they are done with it.';

/** A conversation and what its answer waits for; `ui` is null while the conversation is being read. */
export interface Source { session: string; running: boolean; ui: UiRequest[] | null }

/** What the page around the hands does: make room before they work, and stop the answer. */
export interface Around {
  /** Before it works on the page; true when the page changed (the panel's sheet closed). */
  begin: () => boolean;
  end: () => void;
  stopAnswer: (session: string) => void;
}

interface Working {
  session: string;
  call: string;
  controller: AbortController;
  taken: boolean;
  /** What came of it, once it is known. */
  result?: UiResult;
  /** How many steps of an act are surely done; nothing else has steps. */
  done?: number;
  /** A note waits for the person: the tab is theirs for minutes. */
  holding?: boolean;
}

const sleep = (ms: number) => new Promise<void>((done) => { setTimeout(done, ms); });
const keyOf = (session: string, call: string) => `${session}/${call}`;
/** It broke with `error`, after the steps that are surely done. */
const broke = (w: Working, error: string): UiResult => ({ error, ...(w.done === undefined ? {} : { done: w.done }) });
/** It was refused with `error` before it began. */
const refusal = (w: Working, error: string): UiResult => ({ ...broke(w, error), ...(w.done === undefined ? {} : { tried: false }) });
const isDo = (v: unknown): v is UiDo => ['look', 'open', 'act', 'point'].some((k) => k in asRecord(v));

export class Hands {
  private sources: Source[] = [];
  /** Requests this tab has taken or tried to take. */
  private readonly tried = new Set<string>();
  private working: Working | null = null;
  /** The conversation whose note still shows. */
  private pointedFrom: string | null = null;

  constructor(private readonly page: string, private readonly shared: () => boolean, private readonly around: Around) {}

  /**
   * What the conversations wait for now. A request that left its conversation's list, or whose
   * conversation ended or went, is withdrawn: the work on it stops. One being read says nothing yet.
   */
  update(sources: Source[]) {
    this.sources = sources;
    const lists = new Map(sources.map((s) => [s.session, s.ui]));
    const gone = (session: string, call: string) => {
      const ui = lists.get(session);
      return ui !== null && !ui?.some((r) => r.call === call);
    };
    for (const key of this.tried) {
      const at = key.indexOf('/');
      if (gone(key.slice(0, at), key.slice(at + 1))) this.tried.delete(key);
    }
    const w = this.working;
    if (w && gone(w.session, w.call)) w.controller.abort();
    if (this.pointedFrom && !sources.some((s) => s.session === this.pointedFrom && s.running)) this.unpoint();
    this.pump();
  }

  /** The person pressed Stop: the work ends now, and so does the answer. */
  stop() {
    const w = this.working;
    if (!w) return;
    w.controller.abort();
    this.around.stopAnswer(w.session);
  }

  /**
   * The page unloads: what was taken gets an answer while it still can, with the steps surely
   * done. The work stops for good, also when the browser brings the page back from its cache, and
   * so does what still waits: shaked no longer waits for it by then.
   */
  left = () => {
    while (this.claim());
    const w = this.working;
    if (!w || w.controller.signal.aborted) return;
    if (w.taken) void sendUiResult(w.session, w.call, this.page, w.result ?? broke(w, LEFT)).catch(() => {});
    w.controller.abort();
  };

  private unpoint() {
    this.pointedFrom = null;
    if (getMarks().pointing && !this.working) setMarks({ pointing: null });
  }

  /** The next request for this tab, if one waits. It is never given again. */
  private claim(): Working | null {
    for (const { session, ui } of this.sources) {
      const call = ui?.find((u) => u.page === this.page && !this.tried.has(keyOf(session, u.call)))?.call;
      if (call === undefined) continue;
      this.tried.add(keyOf(session, call));
      return { session, call, controller: new AbortController(), taken: false };
    }
    return null;
  }

  private pump() {
    if (this.working?.holding) this.refuseAll();
    if (this.working) return;
    const w = this.claim();
    if (!w) return;
    this.working = w;
    void this.work(w).finally(() => {
      this.working = null;
      setMarks({ working: null });
      this.pump();
    });
  }

  /**
   * While a note waits for the person, other conversations' requests are taken and told the tab is
   * busy: the person isn't interrupted, and their model learns the true reason, not a closed page.
   */
  private refuseAll() {
    for (let w = this.claim(); w; w = this.claim()) {
      const refused = w;
      void this.take(refused).then((taken) => (taken ? this.deliver(refused, refusal(refused, BUSY)) : undefined));
    }
  }

  /** Takes the request: null when another tab or an earlier try has it, it is gone, or the answer was lost. */
  private async take(w: Working): Promise<UiTake | null> {
    try {
      const taken = await takeUi(w.session, w.call, this.page);
      w.taken = true;
      if ('act' in asRecord(taken.do)) w.done = 0;
      return taken;
    } catch {
      return null;
    }
  }

  private async work(w: Working) {
    const taken = await this.take(w);
    if (!taken || w.controller.signal.aborted) return;
    setMarks({ working: w.session });
    this.pointedFrom = null;
    w.result = await this.doing(taken, w);
    w.holding = false;
    if (getMarks().pointing) this.pointedFrom = w.session;
    if (!w.controller.signal.aborted) await this.deliver(w, w.result);
  }

  private async doing(taken: UiTake, w: Working): Promise<UiResult> {
    const { signal } = w.controller;
    const moved = this.around.begin();
    try {
      if (moved) await settle(signal);
      // Withdrawn, or the page unloads: it never begins, and nobody waits for this answer.
      if (signal.aborted) return refusal(w, STOPPED);
      if (!isDo(taken.do)) return { error: UNKNOWN };
      return await perform(taken.do, {
        agreed: taken.agreed === true, warned: taken.warned === true, signal, shared: this.shared(),
        onStep: (done) => { w.done = done; },
        onWait: () => { w.holding = true; this.refuseAll(); },
      });
    } catch (e) {
      return broke(w, `The page failed: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      this.around.end();
    }
  }

  /** Sends the result until shaked answers; it keeps the first and refuses what comes too late. */
  private async deliver(w: Working, result: UiResult) {
    let wait = RESULT_FIRST_WAIT;
    for (const until = Date.now() + RESULT_FOR; ;) {
      try {
        await sendUiResult(w.session, w.call, this.page, result);
        return;
      } catch (e) {
        if (e instanceof ApiError && e.status < 500) return;
      }
      if (Date.now() + wait > until) return;
      await sleep(wait);
      wait = Math.min(wait * 2, RESULT_LONGEST_WAIT);
    }
  }
}
