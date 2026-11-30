// What a page is called for the person ("Run · step 17"), and the questions that fit it.

type PageKind = 'run' | 'results' | 'compare' | 'editor' | 'other';

const KINDS: [RegExp, PageKind, string][] = [
  [/^\/(runs|world|control)\/[^/]+\/[^/]+/, 'run', 'Run'],
  [/^\/compare(\/|$)/, 'compare', 'Comparison of runs'],
  [/^\/experiments\/compare$/, 'results', 'Comparison of experiments'],
  [/^\/experiments\/new(\/|$)/, 'other', 'New experiment'],
  [/^\/experiments\/file\/[^/]+/, 'editor', 'Experiment'],
  [/^\/experiments\/[^/]+$/, 'results', 'Experiment results'],
  [/^\/worlds\/new$/, 'other', 'New world'],
  [/^\/worlds\/[^/]+$/, 'editor', 'World'],
  [/^\/scenarios\/[^/]+$/, 'editor', 'Scenario'],
  [/^\/setups\/[^/]+$/, 'editor', 'Agent setup'],
];

const LISTS: Record<string, string> = {
  '/': 'Home', '/experiments': 'Experiments', '/runs': 'Runs', '/run': 'Run once', '/worlds': 'Worlds', '/scenarios': 'Scenarios',
  '/setups': 'Agent setups', '/team': 'Team editor', '/runtimes': 'Runtimes', '/connect': 'Connect an agent', '/get-started': 'Get started',
};

interface Page { kind: PageKind; label: string }

/** The page at a path and query. */
function pageOf(path: string): Page {
  const [pathname, search = ''] = path.split('?');
  const q = new URLSearchParams(search);
  if (pathname === '/run' && q.get('branch')) return { kind: 'run', label: 'Run' };
  const found = KINDS.find(([re]) => re.test(pathname));
  if (found) return { kind: found[1], label: found[2] };
  return { kind: 'other', label: LISTS[pathname] ?? (pathname.startsWith('/settings') ? 'Settings' : 'This page') };
}

/** What the assistant sees, in a few words: "Run · step 17". */
export function pageLabel(path: string): string {
  const step = new URLSearchParams(path.split('?')[1]).get('step');
  const { label, kind } = pageOf(path);
  return kind === 'run' && step && /^\d+$/.test(step) ? `${label} · step ${step}` : label;
}

const FAILED = /^Status: (Failed|Infra error|Over budget)/;

/** `unseen`: the page doesn't go along (not shared, or private), so nothing may be about "this" or about showing it. */
const SUGGESTIONS: Record<PageKind | 'failed' | 'unseen', string[]> = {
  failed: ['Why did this fail?', 'What would fix it?', 'Compare it with a run that passed'],
  run: ['What did the agents do?', 'Where did the time and money go?', 'How could this run be cheaper?'],
  results: ['Which setup is best, and is the difference real?', 'How can I make this cheaper?', 'Why did the failed runs fail?'],
  compare: ['Which run did better, and why?', 'What is the first difference that matters?', 'What should I try next?'],
  editor: ['Check this for mistakes', 'What does this section do?', 'What should I change first?'],
  other: ['Show me around', 'Help me set up my first experiment', 'Show me my latest failed runs'],
  unseen: ['Help me set up my first experiment', 'How do I connect my own agent?', 'Show me my latest failed runs'],
};

/** The questions to offer on the page at `path` (empty when it doesn't go along), which reports `details`. */
export function suggestionsFor(path: string, details: string[]): string[] {
  if (!path) return SUGGESTIONS.unseen;
  const { kind } = pageOf(path);
  return SUGGESTIONS[kind === 'run' && details.some((d) => FAILED.test(d)) ? 'failed' : kind];
}
