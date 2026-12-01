// A file experiment's problems, shown first, and its configuration, folded under its runs: what it
// comes to on hovering the title; open, its parent and the editor for its choices.
import { AlertTriangle } from 'lucide-react';
import { useState } from 'react';
import { Link } from 'react-router-dom';
import { Section } from '@/components/ui/card';
import { Hint } from '@/components/ui/hint';
import ExperimentSettings from '@/features/editors/experiment/ExperimentSettings';
import { useOnScreen } from '@/hooks/useOnScreen';
import { usd } from '@/lib/format';
import { plural } from '@/lib/plural';
import type { ExperimentBody, Problem } from '@/model/project';
import { Fold } from './Fold';

/** "3 setups × 5 runs = 15 runs · paired seeds · $1.50 cap a run". */
export function configLine(body: ExperimentBody): string {
  const per = body.repeats.per_setup;
  const parts = [`${plural(body.setups.length, 'setup')} × ${plural(per, 'run')} = ${plural(body.setups.length * per, 'run')}`];
  if (body.repeats.paired_seeds !== false) parts.push('paired seeds');
  parts.push(body.budget?.per_run_usd != null ? `${usd(body.budget.per_run_usd)} cap a run` : 'no cap per run');
  if (body.budget?.per_deployment_usd != null) parts.push(`${usd(body.budget.per_deployment_usd)} a deployment`);
  return parts.join(' · ');
}

export function FileProblems({ problems }: { problems: Problem[] }) {
  useOnScreen('Problems in its file', problems.map((p) => p.message).join('; '));
  if (!problems.length) return null;
  return (
    <Section title="Problems">
      <ul className="flex flex-col">
        {problems.map((p) => (
          <li key={`${p.pointer}${p.message}`} className="flex items-center gap-2 py-1 text-sm text-warn">
            <AlertTriangle className="size-4 shrink-0" aria-hidden="true" />{p.message}
          </li>
        ))}
      </ul>
    </Section>
  );
}

export default function FileConfig({ id, body, revision, labels, onSaved }: {
  id: string;
  body: ExperimentBody;
  revision?: number;
  labels: Record<string, string>;
  onSaved: () => void;
}) {
  const [open, setOpen] = useState(false);
  useOnScreen('Configuration', open ? `open, ${configLine(body)}` : null);
  return (
    <Fold onToggle={setOpen} title={<Hint hint={configLine(body)}>Configuration</Hint>}>
      <div className="flex flex-col gap-3">
        {body.parent && <p className="text-sm text-muted">Branched from <Link className="text-fg underline underline-offset-2" to={`/experiments/file/${body.parent}`}>{labels[body.parent] ?? body.parent}</Link></p>}
        <ExperimentSettings id={id} body={body} revision={revision} onSaved={onSaved} />
      </div>
    </Fold>
  );
}
