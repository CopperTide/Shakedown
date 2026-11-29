// What this browser remembers of the assistant; nothing when storage is unavailable.

export const KEYS = {
  open: 'shakedown.assistant.open',
  session: 'shakedown.assistant.session',
  width: 'shakedown.assistant.width',
  screen: 'shakedown.assistant.screen',
} as const;

type Key = (typeof KEYS)[keyof typeof KEYS];

export function recall(key: Key): string | null {
  try { return localStorage.getItem(key); } catch { return null; }
}

export function remember(key: Key, value: string | null): void {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch { /* storage unavailable: it holds for this page only */ }
}
