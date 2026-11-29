// @vitest-environment jsdom
import { cleanup, render } from '@testing-library/react';
import { afterEach, expect, it } from 'vitest';
import { onScreen, useOnScreen } from './useOnScreen';

afterEach(cleanup);

function Shows({ name = 'Tab', value }: { name?: string; value: string | boolean | null }) {
  useOnScreen(name, value);
  return null;
}

it('reports what a component shows, newest last, until it is empty or unmounts', () => {
  const both = (tab: string | null, dirty: boolean) => <><Shows value={tab} /><Shows name="Unsaved changes" value={dirty} /></>;
  const { rerender, unmount } = render(both('Timeline', true));
  expect(onScreen()).toEqual(['Tab: Timeline', 'Unsaved changes: yes']);
  rerender(both('Event log', true));
  expect(onScreen()).toEqual(['Unsaved changes: yes', 'Tab: Event log']);
  rerender(both(null, false));
  expect(onScreen()).toEqual([]);
  rerender(both('Agent', false));
  unmount();
  expect(onScreen()).toEqual([]);
});
