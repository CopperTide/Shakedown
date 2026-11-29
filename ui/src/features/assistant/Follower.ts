// Follows one conversation over server-sent events. The browser reconnects by itself after a lost
// connection, but gives up when shaked answers with an error; then this tries again, ever later.
// A connection can also die unnoticed (a proxy, a laptop that slept). shaked is never silent for
// long, so one that is gets replaced.
import { ApiError } from '@/api/client';
import { follow, getSession } from '@/api/assistant';
import type { AssistantEvent } from '@/model/assistant';
import { parseEvent } from './events';

const FIRST_WAIT = 1000;
const LONGEST_WAIT = 15_000;
/** shaked says something at least every 10 seconds. */
export const SILENT_TOO_LONG = 30_000;

interface Heard {
  /** An event. The first one after each connection is the whole conversation. */
  event: (e: AssistantEvent) => void;
  /** Whether the connection is lost. */
  lost: (lost: boolean) => void;
  /** The conversation doesn't exist any more. */
  gone: () => void;
}

export class Follower {
  private source: EventSource | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private silence: ReturnType<typeof setTimeout> | undefined;
  private wait = FIRST_WAIT;
  private closed = false;

  constructor(readonly id: string, private readonly heard: Heard) {
    this.connect();
  }

  private connect() {
    if (this.closed) return;
    const source = follow(this.id);
    this.source = source;
    this.listen();
    source.onmessage = (m) => {
      if (this.source !== source) return;
      this.listen();
      const e = parseEvent(String(m.data));
      if (!e) return;
      this.wait = FIRST_WAIT;
      this.heard.lost(false);
      this.heard.event(e);
    };
    source.onerror = () => {
      if (this.source !== source) return;
      this.heard.lost(true);
      if (source.readyState === EventSource.CLOSED) this.again();
    };
  }

  /** Replaces the connection unless something is heard on it in time. */
  private listen() {
    clearTimeout(this.silence);
    this.silence = setTimeout(() => {
      this.source?.close();
      this.connect();
    }, SILENT_TOO_LONG);
  }

  /** Connects again after a while, unless the conversation is gone. */
  private again() {
    clearTimeout(this.silence);
    this.source?.close();
    this.source = null;
    this.timer = setTimeout(() => {
      getSession(this.id).then(() => this.connect(), (e: unknown) => {
        if (this.closed) return;
        if (e instanceof ApiError && e.status === 404) { this.close(); this.heard.gone(); } else this.again();
      });
    }, this.wait);
    this.wait = Math.min(this.wait * 2, LONGEST_WAIT);
  }

  close() {
    this.closed = true;
    clearTimeout(this.timer);
    clearTimeout(this.silence);
    this.source?.close();
    this.source = null;
  }
}
