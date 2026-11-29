// Following a conversation: a connection that died unnoticed is replaced.
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { Follower, SILENT_TOO_LONG } from './Follower';
import { FakeStream, mockApi, view } from './testing';

beforeEach(() => { vi.useFakeTimers(); mockApi({}); });
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); });

const start = () => {
  const heard = { event: vi.fn(), lost: vi.fn(), gone: vi.fn() };
  return { heard, follower: new Follower('s1', heard) };
};
const pass = (ms: number) => vi.advanceTimersByTimeAsync(ms);

it('keeps a quiet connection that pings, and replaces a silent one', async () => {
  const { heard, follower } = start();
  const first = FakeStream.last;
  first.session(view([]));
  for (let i = 0; i < 6; i++) {
    await pass(SILENT_TOO_LONG - 1);
    first.onmessage?.({ data: '{"type":"ping"}' });
  }
  expect(FakeStream.open).toEqual([first]);
  await pass(SILENT_TOO_LONG);
  expect(first.readyState).toBe(FakeStream.CLOSED);
  expect(FakeStream.open).toEqual([FakeStream.last]);
  FakeStream.last.session(view([]));
  expect(heard.event).toHaveBeenCalledTimes(2);
  follower.close();
});

it('waits for nothing once it is closed', async () => {
  const { follower } = start();
  follower.close();
  await pass(SILENT_TOO_LONG * 2);
  expect(FakeStream.all).toHaveLength(1);
});
