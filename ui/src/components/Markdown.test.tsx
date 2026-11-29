// @vitest-environment jsdom
import { render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { describe, expect, it } from 'vitest';
import Markdown from './Markdown';

describe('Markdown', () => {
  it('renders bold, lists and code instead of their marks', () => {
    const { container } = render(<Markdown text={'**UA525 (AUS):** delay\n\n1. Report findings\n2. Rebook `UA2206`'} />);
    expect(screen.getByText('UA525 (AUS):').tagName).toBe('STRONG');
    expect(container.querySelectorAll('ol li')).toHaveLength(2);
    expect(screen.getByText('UA2206').tagName).toBe('CODE');
    expect(container.textContent).not.toContain('**');
  });
  it('opens links into the app in place when asked to, and every other link in a new tab', () => {
    const { container } = render(<MemoryRouter><Markdown appLinks text={'[a](/runs/r/b?step=17) [b](https://example.com) [c](//evil.example)'} /></MemoryRouter>);
    const targets = [...container.querySelectorAll('a')].map((a) => [a.textContent, a.getAttribute('target')]);
    expect(targets).toEqual([['a', null], ['b', '_blank'], ['c', '_blank']]);
  });
  it('names an image and never loads it', () => {
    const { container } = render(<Markdown text={'![a chart](https://evil.example/?d=secret) and ![][1]\n\n[1]: https://evil.example/x.png'} />);
    expect(container.querySelector('img')).toBeNull();
    expect(container.textContent).toContain('[image: a chart]');
  });
  it('never renders raw HTML from the text', () => {
    const { container } = render(<Markdown text={'hi <img src=x onerror="alert(1)"> <script>bad()</script>'} />);
    expect(container.querySelector('img')).toBeNull();
    expect(container.querySelector('script')).toBeNull();
  });
});
