// Project settings: its name, the assistant's model, how to use Shakedown from an agent, and
// undoing the last delete.
import { useEffect, useState } from 'react';
import { updateSettings } from '@/api/project';
import { Section } from '@/components/ui/card';
import { FormRow } from '@/components/ui/form-row';
import { Input } from '@/components/ui/input';
import { LoadingState } from '@/components/ui/state';
import EditorFrame from '@/features/editors/EditorFrame';
import { useProject } from '@/hooks/useProject';
import { errorMessage } from '@/lib/errors';
import { type SettingsForm, formFrom, settingsFrom } from './project';
import LastDelete from './LastDelete';
import { SettingsTabs } from './SettingsPage';
import UseFromAgent from './UseFromAgent';

const SECTIONS = [{ id: 'project', label: 'Project' }, { id: 'assistant', label: 'Assistant' }, { id: 'mcp', label: 'Use from an agent' }, { id: 'trash', label: 'Deleted files' }];

function SectionFor({ id, f, set }: { id: string; f: SettingsForm; set: (p: Partial<SettingsForm>) => void }) {
  if (id === 'mcp') return <UseFromAgent />;
  if (id === 'trash') return <LastDelete />;
  if (id === 'assistant') return (
    <Section title="Assistant" hint="The chat on every page, on your own model key.">
      <FormRow label="Model" help="Empty: the default provider's default model."><Input aria-label="Model" value={f.model} onChange={(e) => set({ model: e.target.value })} placeholder="claude-sonnet" /></FormRow>
      <FormRow label="Provider" help="anthropic, openai, openrouter or local:<name>."><Input aria-label="Provider" value={f.provider} onChange={(e) => set({ provider: e.target.value })} /></FormRow>
    </Section>);
  return <Section title="Project"><FormRow label="Name" help="Shown in the sidebar and on reports."><Input aria-label="Project name" value={f.name} onChange={(e) => set({ name: e.target.value })} /></FormRow></Section>;
}

export default function ProjectSettingsPage() {
  const project = useProject();
  const settings = project.data?.open ? project.data.status.settings : undefined;
  const [f, setF] = useState<SettingsForm | null>(null);
  const [active, setActive] = useState('project');
  const [error, setError] = useState<string | null>(null);
  useEffect(() => { if (settings) setF(formFrom(settings)); }, [settings]);
  if (!settings || !f) return <LoadingState label="Loading the project's settings" />;
  const save = async () => { try { await updateSettings(settingsFrom(settings, f), project.data?.open ? project.data.status.revision : undefined); setError(null); project.reload(); } catch (e) { setError(errorMessage(e)); } };
  return (
    <EditorFrame title="Settings" nav={<SettingsTabs />} sections={SECTIONS} active={active} onSelect={setActive} dirty={JSON.stringify(f) !== JSON.stringify(formFrom(settings))}
      onSave={() => { void save(); }} onDiscard={() => setF(formFrom(settings))} saving={false} error={error ? { message: error } : null}>
      <SectionFor id={active} f={f} set={(p) => setF({ ...f, ...p })} />
    </EditorFrame>
  );
}
