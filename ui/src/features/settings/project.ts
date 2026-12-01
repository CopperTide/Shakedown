// The project settings form, and the settings it writes. Pure, so it is tested alone.
import type { ProjectSettings } from '@/model/project';

export interface SettingsForm {
  name: string;
  model: string;
  provider: string;
}

export function formFrom(s: ProjectSettings): SettingsForm {
  return { name: s.name, model: s.assistant?.model ?? '', provider: s.assistant?.provider ?? '' };
}

/** `base` with the form applied. */
export function settingsFrom(base: ProjectSettings, f: SettingsForm): ProjectSettings {
  const next: ProjectSettings = { ...base, name: f.name };
  if (f.model.trim()) next.assistant = { model: f.model.trim(), ...(f.provider.trim() ? { provider: f.provider.trim() } : {}) };
  else delete next.assistant;
  return next;
}
