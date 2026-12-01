// Settings: Connections & models, Project settings, Assistant and Advanced (runtimes, telemetry,
// API tokens, connecting an agent), as pages under one header.
import type { ReactNode } from 'react';
import { useLocation } from 'react-router-dom';
import { PageBody, PageHeader } from '@/components/ui/page';
import { TabLink, TabLinks } from '@/components/ui/tabs';

/** The tabs; Advanced also covers the pages it lists that live under /settings. */
const TABS = [
  { to: '/settings/models', label: 'Connections & models', match: /^\/settings\/models$/ },
  { to: '/settings/project', label: 'Project settings', match: /^\/settings\/project$/ },
  { to: '/settings/assistant', label: 'Assistant', match: /^\/settings\/assistant$/ },
  { to: '/settings/advanced', label: 'Advanced', match: /^\/settings\/(advanced|observability|tokens)$/ },
];

/** The Settings tabs, the current one marked. */
export function SettingsTabs() {
  const { pathname } = useLocation();
  return (
    <TabLinks label="Settings" className="mt-2">
      {TABS.map((t) => <TabLink key={t.to} to={t.to} active={t.match.test(pathname)}>{t.label}</TabLink>)}
    </TabLinks>
  );
}

export default function SettingsPage({ children }: { children: ReactNode }) {
  return (
    <>
      <PageHeader title="Settings" width="default"><SettingsTabs /></PageHeader>
      <PageBody width="default" className="flex flex-col gap-8">{children}</PageBody>
    </>
  );
}
