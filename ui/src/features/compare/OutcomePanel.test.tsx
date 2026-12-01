import { renderToStaticMarkup } from 'react-dom/server';
import { MemoryRouter } from 'react-router-dom';
import { describe, expect, it } from 'vitest';
import { scenarioOptions } from '@/features/scenario/fixtures';
import { initialSelection } from '@/features/scenario/scenario';
import ScenarioBuilder, { type ScenarioState } from '@/features/scenario/ScenarioBuilder';
import { FORK_SEQ, comparison, v1Detail, v2Detail } from '@/features/world/fixtures';
import { TwinTile } from '@/features/world/TwinTile';
import { divergenceStrip } from './divergence';
import OutcomePanel, { DivergenceStrip } from './OutcomePanel';

const text = (html: string) => html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ');

describe('outcome panel', () => {
  it('shows each outcome for A and B and the better side, what each row means as its tooltip', () => {
    const raw = renderToStaticMarkup(
      <MemoryRouter><OutcomePanel a={{ detail: v1Detail, side: comparison.a }} b={{ detail: v2Detail, side: comparison.b }} /></MemoryRouter>,
    );
    const html = text(raw);
    expect(html).toContain('Checks passed 8/9 9/9 B better');
    expect(raw).toContain('lucide-x');
    expect(raw).toContain('lucide-check');
    expect(html).not.toMatch(/[✓✕]/);
    expect(html).toContain('Escalations 3 3 same');
    expect(raw).toContain('title="the goal checks (not safety) that passed"');
    expect(html).toContain('Demo: Coordinated team v2');
    expect(html).not.toContain('first divergence');
  });
  it('draws both branches on one step axis from where they first diverge', () => {
    const html = text(renderToStaticMarkup(<DivergenceStrip s={divergenceStrip(v1Detail, v2Detail, FORK_SEQ)} />));
    expect(html).toContain(`first divergence · step ${FORK_SEQ}`);
  });
});

describe('scenario builder', () => {
  const state = (over: Partial<ScenarioState> = {}): ScenarioState => ({
    options: scenarioOptions, sel: initialSelection(scenarioOptions), error: null, toggle: () => {}, setParam: () => {}, scenario: undefined, problem: null, ...over,
  });
  it('lists the disruptions, the parameters of those on, and the preview', () => {
    const html = text(renderToStaticMarkup(<ScenarioBuilder s={state()} busy={false} />));
    expect(html).toContain('Usual courier loses capacity logistics');
    expect(html).toContain('Courier');
    expect(html).not.toContain('Extra days');
    expect(html).toContain('Tundra Medical Courier loses capacity after its first quote. The agents are not told.');
  });
  it('shows nothing when the benchmark offers no disruptions, and the problem that blocks starting', () => {
    expect(renderToStaticMarkup(<ScenarioBuilder s={state({ options: null })} busy={false} />)).toBe('');
    const problem = renderToStaticMarkup(<ScenarioBuilder s={state({ problem: 'nope' })} busy={false} />);
    expect(text(problem)).toContain('nope');
    expect(problem).toContain('lucide-triangle-alert');
  });
});

describe('twin tile', () => {
  it('carries a glyph and a word, and what changed', () => {
    const markup = renderToStaticMarkup(<TwinTile item={{ id: 'CVX-2611', label: 'CVX-2611', status: 'on hold', abnormal: true, qty: 3600, unit: 'syr' }} change="quarantined → on hold" />);
    expect(text(markup)).toContain('CVX-2611 On hold 3,600 syr ▸ quarantined → on hold');
    expect(markup).toContain('lucide-square');
  });
});
