// The scenario at a glance: the ticket, its events in the order they fire, and the experiments playing it.
import { Section } from '@/components/ui/card';
import type { ItemSummary, ScenarioBody } from '@/model/project';
import { EditorSection } from '../fields';
import { timeline } from './events';
import ScenarioExperiments from './ScenarioExperiments';

export default function ScenarioOverview({ scenario, experiments }: { scenario: ScenarioBody; experiments: ItemSummary[] }) {
  const { timed, byCalls } = timeline(scenario.events ?? []);
  return (
    <EditorSection title="Overview" about="What goes in, what must hold during the run, and what must be true at the end.">
      <Section title="Ticket"><p className="max-w-prose text-sm whitespace-pre-wrap">{scenario.task || 'No ticket yet.'}</p></Section>
      <Section title="Timeline" description={`${timed.length + byCalls.length} events · ${scenario.gates?.length ?? 0} gates · ${scenario.checks?.length ?? 0} checks`}>
        {timed.length + byCalls.length > 0 && (
          <ol className="divide-y divide-line border-y border-line">
            {timed.map((e, i) => <li key={`t${i}`} className="flex gap-3 px-2 py-2 text-sm"><span className="w-14 font-mono text-muted">{e.at}</span>{e.name}</li>)}
            {byCalls.map((e, i) => <li key={`c${i}`} className="flex gap-3 px-2 py-2 text-sm"><span className="w-14 font-mono text-muted">#{e.after_calls}</span>{e.name}</li>)}
          </ol>
        )}
      </Section>
      <ScenarioExperiments experiments={experiments} />
    </EditorSection>
  );
}
