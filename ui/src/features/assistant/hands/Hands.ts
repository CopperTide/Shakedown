// This tab's hands. It hears what answers wait for it to do (the `ui` list of the open
// conversation and of those that run in the background), takes each request once, does it, and
// sends what came of it until shaked has it. One request at a time, and each at most once: a take
// that is lost is never tried again.
import { sendUiResult, takeUi } from '@/api/assistant';
import { ApiError } from '@/api/client';
import { asRecord } from '@/lib/record';
import type { UiDo, UiRequest, UiResult, UiTake } from '@/model/assistant';
import { getMarks, setMarks } from './marks';
import { UNKNOWN, perform } from './perform';
import { settle } from './settle';

export const RESULT_FIRST_WAIT = 500;
export const RESULT_LONGEST_WAIT = 8000;
/** Longer than shaked waits for any result, a note that waits for Next aside. */
export const RESULT_FOR = 2 * 60_000;
export const LEFT = 'The page was closed or reloaded while it worked, so what was done is unknown. Look before you do anything else.';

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
}

const sleep = (ms: number) => new Promise<void>((done) => { setTimeout(done, ms); });
const keyOf = (session: string, call: string) => `${session}/${call}`;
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

  /** The page unloads: what was taken gets an answer while it still can. */
  left = () => {
    const w = this.working;
    if (w?.taken && !w.controller.signal.aborted) void sendUiResult(w.session, w.call, this.page, w.result ?? { error: LEFT }).catch(() => {});
  };

  private unpoint() {
    this.pointedFrom = null;
    if (getMarks().pointing && !this.working) setMarks({ pointing: null });
  }

  /** The next request for this tab, if one waits. */
  private waiting(): { session: string; call: string } | null {
    for (const s of this.sources) {
      const r = s.ui?.find((u) => u.page === this.page && !this.tried.has(keyOf(s.session, u.call)));
      if (r) return { session: s.session, call: r.call };
    }
    return null;
  }

  private pump() {
    if (this.working) return;
    const next = this.waiting();
    if (!next) return;
    this.tried.add(keyOf(next.session, next.call));
    const w: Working = { ...next, controller: new AbortController(), taken: false };
    this.working = w;
    void this.work(w).finally(() => {
      this.working = null;
      setMarks({ working: null });
      this.pump();
    });
  }

  /** Takes the request: null when another tab or an earlier try has it, it is gone, or the answer was lost. */
  private async take(w: Working): Promise<UiTake | null> {
    try {
      const taken = await takeUi(w.session, w.call, this.page);
      w.taken = true;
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
    w.result = await this.doing(taken, w.controller.signal);
    if (getMarks().pointing) this.pointedFrom = w.session;
    if (!w.controller.signal.aborted) await this.deliver(w, w.result);
  }

  private async doing(taken: UiTake, signal: AbortSignal): Promise<UiResult> {
    const moved = this.around.begin();
    try {
      if (moved) await settle(signal);
      if (!isDo(taken.do)) return { error: UNKNOWN };
      return await perform(taken.do, { agreed: taken.agreed === true, warned: taken.warned === true, signal, shared: this.shared() });
    } catch (e) {
      return { error: `The page failed: ${e instanceof Error ? e.message : String(e)}` };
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
