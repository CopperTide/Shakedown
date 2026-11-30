// Settings › Assistant: what the assistant keeps and can use for this project, one card each. A
// private page: the assistant sees only its path and title (screen/privacy.ts).
import KitList from './KitList';
import MemoryEditor from './MemoryEditor';
import SettingsPage from './SettingsPage';
import ToolServers from './ToolServers';

export default function AssistantSettingsPage() {
  return (
    <SettingsPage>
      <MemoryEditor />
      <KitList />
      <ToolServers />
    </SettingsPage>
  );
}
