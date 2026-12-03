// @vitest-environment jsdom
// Shipped examples on Home: listed with their worlds on hover, nothing posted until Add, then one
// confirmed add that opens Experiments. Where none are shipped (or the list fails) nothing shows.
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { forgetShared } from '@/hooks/query';
import ShippedExamples from './ShippedExamples';

const OPS = { id: 'ops-desks', name: 'Operations desks', worlds: ['dc-shift', 'freight-desk'] };

function mockFetch(examples: unknown[] | null) {
  const fetch = vi.fn(async (_url: string, init?: RequestInit) => {
    if (examples === null) return new Response(JSON.stringify({ error: 'not found' }), { status: 404 });
    if (init?.method === 'POST') return new Response(JSON.stringify({ id: 'ops-desks', written: [{ kind: 'worlds', id: 'dc-shift', label: 'x' }] }));
    return new Response(JSON.stringify({ examples }));
  });
  vi.stubGlobal('fetch', fetch);
  return fetch;
}

function show() {
  render(
    <MemoryRouter initialEntries={['/']}>
      <Routes>
        <Route path="/" element={<ShippedExamples />} />
        <Route path="/experiments" element={<p>experiments page</p>} />
      </Routes>
    </MemoryRouter>,
  );
}

describe('shipped examples', () => {
  beforeEach(() => forgetShared());
  afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

  it('a_shipped_example_is_added_only_on_add_and_opens_experiments', async () => {
    const fetch = mockFetch([OPS]);
    show();
    const add = await screen.findByRole('button', { name: /add/i });
    expect(screen.getByText('Operations desks')).toBeTruthy();
    expect(fetch.mock.calls.some(([, i]) => i?.method === 'POST')).toBe(false);
    fireEvent.click(add);
    await screen.findByText('experiments page');
    const post = fetch.mock.calls.find(([, i]) => i?.method === 'POST');
    expect(JSON.parse(String(post?.[1]?.body))).toEqual({ id: 'ops-desks', confirm: true });
  });

  it('nothing_shows_where_no_example_is_shipped_or_none_runs_here', async () => {
    const fetch = mockFetch([{ ...OPS, worlds: [] }]);
    show();
    await waitFor(() => expect(fetch).toHaveBeenCalled());
    expect(screen.queryByText('Examples')).toBeNull();
    cleanup();
    forgetShared();
    mockFetch(null);
    show();
    await waitFor(() => expect(screen.queryByRole('button')).toBeNull());
  });
});
