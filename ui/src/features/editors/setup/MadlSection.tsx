// A MADL team: its checks, and its agents and connections drawn from the file.
import { madlOf } from '@/api/project';
import { Section } from '@/components/ui/card';
import { MarkIcon } from '@/components/ui/mark-icon';
import { ErrorState } from '@/components/ui/state';
import { useQuery } from '@/hooks/useQuery';
import { EditorSection } from '../fields';
import TeamGraph from './TeamGraph';

export default function MadlSection({ id }: { id: string }) {
  const q = useQuery(`madl:${id}`, () => madlOf(id));
  return (
    <EditorSection title="Team graph" about="Read from the team's MADL file: every agent and connection, and the MADL checks.">
      {q.error && <ErrorState error={q.error} onRetry={q.reload} />}
      {q.data && (
        <>
          <Section title={q.data.valid ? 'Valid MADL' : 'Problems in the MADL file'}>
            {q.data.diagnostics.length === 0
              ? <p className="flex items-center gap-2 text-sm text-ok"><MarkIcon glyph="✓" />Every check passed.</p>
              : <ul className="divide-y divide-line border-y border-line">{q.data.diagnostics.map((d, i) => (
                  <li key={i} className="grid gap-1 px-2 py-3 text-sm">
                    <span className={d.severity === 'error' ? 'text-alarm' : 'text-warn'}>{d.message}</span>
                    <span className="font-mono text-xs text-faint">{d.code} · {d.pointer}</span>
                  </li>))}</ul>}
          </Section>
          <Section title="Agents and connections"><div className="rounded-lg border border-line bg-surface"><TeamGraph graph={q.data.graph} /></div></Section>
        </>
      )}
    </EditorSection>
  );
}
