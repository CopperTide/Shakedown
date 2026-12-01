// The scenario's inputs: its world, the runtime task it plays, and the ticket text (a run plays the task as the runtime defines it).
import { listItems } from '@/api/project';
import { useQuery } from '@/hooks/useQuery';
import type { ScenarioBody } from '@/model/project';
import { setIn } from '../edit';
import { ChoiceField, EditorSection, TextField } from '../fields';
import TaskPicker from './TaskPicker';

export default function InputsSection({ scenario, onChange }: { scenario: ScenarioBody; onChange: (s: ScenarioBody) => void }) {
  const worlds = useQuery('items:worlds', () => listItems('worlds'));
  const options = [{ value: '', label: 'Choose a world' }, ...(worlds.data?.items ?? []).map((w) => ({ value: w.id, label: w.label }))];
  return (
    <EditorSection title="Inputs" about="A run plays the task as the runtime defines it (its customer, its ticket and its checks), starting from the world's data.">
      <div className="grid max-w-2xl gap-4">
        <ChoiceField label="World" value={scenario.world} options={options} onChange={(v) => onChange(setIn(scenario, ['world'], v))} />
        <TaskPicker world={scenario.world} value={scenario.preset ?? ''} onChange={(v) => onChange(setIn(scenario, ['preset'], v))} />
        <TextField label="Ticket" hint="Written the way you would write it to a person." multiline value={scenario.task} onChange={(v) => onChange(setIn(scenario, ['task'], v))} />
      </div>
    </EditorSection>
  );
}
