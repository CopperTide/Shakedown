import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { AgentSpec, BranchDetail } from '@/model/types';
import { AgentEdit, CapField } from './ForkPanel';

const branch = (max_cost_usd: number | null) => ({ budget: { max_cost_usd, estimate_usd: null } }) as BranchDetail;

describe('fork panel', () => {
  it("the cap box names the run's cap it keeps when empty, and marks a bad entry", () => {
    const empty = renderToStaticMarkup(<CapField text="" branch={branch(4)} onText={() => {}} />);
    expect(empty).toContain('Spend cap (USD)');
    expect(empty).toContain('placeholder="$4.00 (this run&#x27;s cap)"');
    expect(empty).toContain('aria-invalid="false"');
    const bad = renderToStaticMarkup(<CapField text="0" branch={branch(null)} onText={() => {}} />);
    expect(bad).toContain('aria-invalid="true"');
    expect(bad).toContain('No cap (as this run)');
  });

  it("an emptied model box shows the agent's model it keeps", () => {
    const agent: AgentSpec = { id: 'a', name: 'A', kind: 'open', provider: 'openrouter', model: 'deepseek/x', prompt: 'p' } as AgentSpec;
    const html = renderToStaticMarkup(<AgentEdit agent={agent} edit={{ model: '' }} list={[]} onEdit={() => {}} />);
    expect(html).toContain('placeholder="deepseek/x (as before)"');
  });
});
