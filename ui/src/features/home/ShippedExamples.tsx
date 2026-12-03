// Example projects shipped with this shaked (project.examples, e.g. the operations desks on hosted):
// one Add per example writes its worlds, scenarios, setups and experiments, then opens Experiments.
// Nothing shows where none are shipped.
import { Plus } from 'lucide-react';
import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { toast } from 'sonner';
import { addShippedExample, shippedExamples, type ShippedExample } from '@/api/project';
import { Button } from '@/components/ui/button';
import { Section } from '@/components/ui/card';
import { Hint } from '@/components/ui/hint';
import { projectChanged } from '@/hooks/useProjectItems';
import { useQuery } from '@/hooks/useQuery';

/** One example: its name (its worlds on hover) and Add. */
function Row({ example }: { example: ShippedExample }) {
  const navigate = useNavigate();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const add = async () => {
    setBusy(true);
    setError(null);
    try {
      const added = await addShippedExample(example.id);
      projectChanged();
      toast(`Added ${example.name}`, { description: `${added.written.length} items` });
      navigate('/experiments');
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <li className="grid gap-1">
      <div className="flex items-center justify-between gap-3">
        <Hint hint={`Worlds: ${example.worlds.join(', ')}`} className="min-w-0 truncate">{example.name}</Hint>
        <Button size="sm" onClick={() => { void add(); }} disabled={busy}><Plus aria-hidden="true" />{busy ? 'Adding…' : 'Add'}</Button>
      </div>
      {error && <p role="alert" className="text-alarm text-sm">{error}</p>}
    </li>
  );
}

export default function ShippedExamples() {
  const examples = useQuery('shipped-examples', shippedExamples);
  const list = (examples.data ?? []).filter((e) => e.worlds.length > 0);
  if (!list.length) return null;
  return (
    <Section title="Examples" hint="Ready-made worlds, agent teams and experiments you can add to this project and run.">
      <ul className="grid gap-3 text-sm">{list.map((e) => <Row key={e.id} example={e} />)}</ul>
    </Section>
  );
}
