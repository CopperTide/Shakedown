// @vitest-environment jsdom
import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import NeedsAHuman from './NeedsAHuman';
import { needsAHuman } from './humans';

vi.mock('./humans', () => ({ needsAHuman: vi.fn() }));

describe('needs a human', () => {
  it('shows one chip per moment, the message only on hover; a click opens the step', () => {
    vi.mocked(needsAHuman).mockReturnValue([{ seq: 1606, at: '13:21', agent: 'dispatcher', kind: 'message_to_person', text: 'Urgent: two stations flagged stale' }]);
    const onSelect = vi.fn();
    render(<NeedsAHuman events={[]} onSelect={onSelect} />);
    expect(screen.getByText(/Needs a human · 1/)).toBeTruthy();
    expect(screen.queryByText(/two stations flagged stale/)).toBeNull();
    const chip = screen.getByRole('button', { name: /Message #1606/ });
    expect(chip.getAttribute('title')).toBe('Urgent: two stations flagged stale');
    fireEvent.click(chip);
    expect(onSelect).toHaveBeenCalledWith(1606);
  });
});
