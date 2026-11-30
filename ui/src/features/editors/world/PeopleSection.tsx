// Simulated people agents can ask, or must ask.
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import type { WorldBody } from '@/model/project';
import { addTo, removeAt } from '../edit';
import { EditorSection, FormSection, ItemRows, TextField } from '../fields';

export default function PeopleSection({ world, onChange }: { world: WorldBody; onChange: (w: WorldBody) => void }) {
  const list = world.people ?? [];
  const [f, setF] = useState({ id: '', label: '', role: '' });
  const add = () => { onChange({ ...world, people: addTo(list, { id: f.id, label: f.label, ...(f.role ? { role: f.role } : {}) }) }); setF({ id: '', label: '', role: '' }); };
  return (
    <EditorSection title="People" about="Simulated approvers, planners and operators that agents can ask, or must ask. Optional. Saved with the world; runs use them once worlds run from their own files.">
      <ItemRows items={list} empty="No simulated people yet." onRemove={(i) => onChange({ ...world, people: removeAt(list, i) })}
        render={(p) => <span><span className="font-medium">{p.label}</span> <span className="text-muted">{p.role}</span></span>} />
      <FormSection title="Add a person" cols={3} actions={<Button disabled={!f.id || !f.label} onClick={add}>Add person</Button>}>
        <TextField label="Person id" mono value={f.id} onChange={(v) => setF({ ...f, id: v })} />
        <TextField label="Person name" value={f.label} onChange={(v) => setF({ ...f, label: v })} placeholder="Planner on call" />
        <TextField label="Role" value={f.role} onChange={(v) => setF({ ...f, role: v })} placeholder="planner" />
      </FormSection>
    </EditorSection>
  );
}
