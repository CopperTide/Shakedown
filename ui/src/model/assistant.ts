// The assistant's conversation as shaked sends it, and what the page says about itself with a question.

export interface Usage {
  calls: number;
  /** Prompt tokens neither read from nor written to the cache. */
  input_tokens: number;
  cache_write_tokens: number;
  cache_read_tokens: number;
  output_tokens: number;
  /** At list price, of the calls whose price is known. */
  cost_usd: number;
  /** What the same calls would have cost without the prompt cache. */
  uncached_cost_usd: number;
  unpriced_calls: number;
  seconds: number;
  first_token_seconds: number | null;
}

export type Access = 'edit' | 'spend' | 'delete';
export type ToolState = 'waiting' | 'running' | 'done' | 'failed' | 'denied' | 'stopped';

export interface UserItem { id: number; kind: 'user'; text: string; seeing: string | null; at: string }
export interface PlanItem { id: number; kind: 'plan'; tier: string; model: string; read_first: string[]; router: string | null; seconds: number }
export interface ThinkingItem { id: number; kind: 'thinking'; text: string }
export interface TextItem { id: number; kind: 'text'; text: string }
export interface ToolItem {
  id: number; kind: 'tool';
  name: string;
  input: unknown;
  state: ToolState;
  /** What it is doing now. */
  progress?: string;
  /** What the person decides before it runs. */
  /** `facts`: what it would use and may spend, as shaked worked it out. A yes counts only while they stay true. */
  approval?: { access: Access; facts?: string[]; diff?: string };
  /** What came of it; the error as a string when it failed, and a very large result as a string too. */
  result?: unknown;
  seconds?: number;
}
export interface NoticeItem { id: number; kind: 'notice'; text: string; error: boolean; retry: boolean }
export interface EndItem { id: number; kind: 'end'; end: 'done' | 'stopped' | 'failed' | 'limit'; usage: Usage; helpers: Usage; seconds: number }

export type Item = UserItem | PlanItem | ThinkingItem | TextItem | ToolItem | NoticeItem | EndItem;

/** A whole conversation. */
export interface SessionView { id: string; title: string; running: boolean; items: Item[]; usage: Usage }

export type AssistantEvent =
  | ({ type: 'session' } & SessionView)
  | { type: 'item'; item: Item }
  | { type: 'delta'; id: number; text: string }
  | { type: 'state'; running: boolean; title: string; usage?: Usage };

export interface SessionSummary { id: string; title: string; updated_at: string }

export type AssistantStatus =
  | { ready: true; models: { fast: string; main: string; deep: string; router: string | null } }
  | { ready: false; why: string };

/** What the page says about itself with a question. */
export interface Screen {
  /** The path and query of the page; empty when the person turned screen context off. */
  path: string;
  title: string;
  /** What is open or chosen, as `name: value` lines, newest last. */
  details: string[];
  selection: string;
  /** Errors and warnings shown, and requests that just failed. */
  problems: string[];
  /** What the person just did, oldest first. */
  recent: string[];
}

/** What to change about agents, by their id. */
export interface AgentChange {
  prompt?: string;
  add_to_prompt?: string;
  model?: string;
  provider?: string;
  kind?: string;
  read_only?: boolean;
  tools?: string[];
}
