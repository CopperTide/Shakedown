// @vitest-environment jsdom
// The team page writes nothing by opening: the browser keeps the team only once the person edits it.
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mockApi } from '@/features/assistant/testing';
import { TEAM_KEY } from '@/hooks/storedTeam';
import type { Team as TeamT } from '@/model/types';
import Team from './TeamPage';

const DEFAULT: TeamT = { id: 'solo', name: 'Solo', agents: [{ id: 'resolver', name: 'Resolver', kind: 'open', model: null, prompt: 'Help.' }] } as TeamT;

afterEach(() => { cleanup(); localStorage.clear(); vi.unstubAllGlobals(); });

describe('the team page', () => {
  it('keeps nothing when it opens, and keeps the team once it is edited', async () => {
    mockApi({ 'GET /api/team/default': DEFAULT, 'GET /api/teams': [DEFAULT] });
    render(<MemoryRouter><Team /></MemoryRouter>);
    const name = await screen.findByDisplayValue('Resolver');
    await new Promise((done) => { setTimeout(done, 50); });
    expect(localStorage.getItem(TEAM_KEY)).toBeNull();
    fireEvent.change(name, { target: { value: 'Fixer' } });
    await waitFor(() => expect(JSON.parse(localStorage.getItem(TEAM_KEY) ?? '{}').agents?.[0]?.name).toBe('Fixer'));
  });
});
