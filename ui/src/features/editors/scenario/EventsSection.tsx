// Failures and disruptions injected during the run, each at a world time or after agent calls.
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Segmented } from '@/components/ui/segmented';
import type { ScenarioBody, ScenarioEvent } from '@/model/project';
import { addTo, removeAt } from '../edit';
import { EditorSection, FieldLabel, FormSection, ItemRows, TextField } from '../fields';
import { type Timing, setTiming } from './events';

function AddEvent({ onAdd }: { onAdd: (e: ScenarioEvent) => void }) {
  const [name, setName] = useState('');
  const [timing, setTimingKind] = useState<Timing>('time');
  const [when, setWhen] = useState('');
  const [fault, setFault] = useState('');
  const add = () => { onAdd(setTiming({ name, ...(fault ? { fault } : {}) }, timing, when)); setName(''); setWhen(''); setFault(''); };
  return (
    <FormSection title="Add an event" actions={<Button disabled={!name || !when} onClick={add}>Add event</Button>}>
      <TextField label="Event name" value={name} onChange={setName} placeholder="Supplier slips" />
      <div className="grid content-start gap-1"><FieldLabel>Fires</FieldLabel>
        <Segmented label="Fires" value={timing} onChange={setTimingKind} options={[{ id: 'time', label: 'At a world time' }, { id: 'calls', label: 'After agent calls' }]} /></div>
      <TextField label={timing === 'time' ? 'World time' : 'Agent calls'} mono value={when} onChange={setWhen} placeholder={timing === 'time' ? '07:30' : '20'} />
      <TextField label="Fault" hint="Optional: the fault the runtime plays." mono value={fault} onChange={setFault} placeholder="lock_contention" />
    </FormSection>
  );
}

export default function EventsSection({ scenario, onChange }: { scenario: ScenarioBody; onChange: (s: ScenarioBody) => void }) {
  const list = scenario.events ?? [];
  return (
    <EditorSection title="Events" about="Failures and disruptions, with when each fires. Runs play each event's fault and parameters; the times are saved with the scenario and runs use them once worlds run from their own files.">
      <ItemRows items={list} empty="No events yet." onRemove={(i) => onChange({ ...scenario, events: removeAt(list, i) })}
        render={(e) => <span><span className="font-mono text-muted">{e.at ?? `#${e.after_calls}`}</span> <span className="font-medium">{e.name}</span>{e.fault && <span className="text-muted"> · {e.fault}</span>}</span>} />
      <AddEvent onAdd={(e) => onChange({ ...scenario, events: addTo(list, e) })} />
    </EditorSection>
  );
}
