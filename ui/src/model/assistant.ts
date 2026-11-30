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

/** `app`: the assistant uses the page the person looks at. `external`: it sends data to a tool server. */
export type Access = 'edit' | 'spend' | 'delete' | 'app' | 'external';
export type ToolState = 'waiting' | 'running' | 'done' | 'failed' | 'denied' | 'stopped';

export interface UserItem { id: number; kind: 'user'; text: string; seeing: string | null; at: string }
/** `skill`: the one loaded for the question, by `/name` or by the router; conversations from before skills have none. */
export interface PlanItem { id: number; kind: 'plan'; tier: string; model: string; read_first: string[]; skill?: string | null; router: string | null; seconds: number }
export interface ThinkingItem { id: number; kind: 'thinking'; text: string }
export interface TextItem { id: number; kind: 'text'; text: string }
export interface ToolItem {
  id: number; kind: 'tool';
  name: string;
  input: unknown;
  state: ToolState;
  /** What it is doing now. */
  progress?: string;
  /** For `delegate`: a row per subagent, in the order of its tasks. It stays once they ended. Read it with `delegation.ts`. */
  subagents?: SubagentRow[];
  /** What the person decides before it runs. */
  /**
   * `facts`: what it would use and may spend, as shaked worked it out. A yes counts only while they stay true.
   * `arguments`, `strict_arguments`: for a call to a tool server, all its arguments as shaked escapes them
   * (`transcript.rs` `Approval`). Calls saved before them have only the facts. Read them with `external.ts`.
   */
  approval?: { access: Access; facts?: string[]; diff?: string; arguments?: string; strict_arguments?: string };
  /** What came of it; the error as a string when it failed, and a very large result as a string too. */
  result?: unknown;
  seconds?: number;
  /**
   * `unknown`: it may have done something, in full or in part, though no answer says so (a lost
   * call to a tool server, a restart or the end of the answer while it ran). Calls saved before it have none.
   */
  outcome?: 'unknown';
}
/** `waiting`: for another with the same prompt to fill the cache. `stopped`: the answer, or shaked, stopped before it ended. */
export type SubagentState = 'waiting' | 'working' | 'reported' | 'failed' | 'stopped';
/** One subagent of a `delegate` call (`transcript.rs` `Subagent`). `doing`: a tool call, or `thinking`, while it works. */
export interface SubagentRow { agent: string; task: string; state: SubagentState; steps: number; cost_usd: number; doing?: string }
/** The model an answer goes on with: `tier` is `fast`, `main` or `deep`, `model` is `provider:model`. */
export interface Switched { tier: string; model: string }
/** `switched`: set when the answer goes on with another model; notices saved before it have none. */
export interface NoticeItem { id: number; kind: 'notice'; text: string; error: boolean; retry: boolean; switched?: Switched }
export interface EndItem { id: number; kind: 'end'; end: 'done' | 'stopped' | 'failed' | 'limit'; usage: Usage; helpers: Usage; seconds: number }

export type Item = UserItem | PlanItem | ThinkingItem | TextItem | ToolItem | NoticeItem | EndItem;

/** What a tab is asked to do on its page, after the person's yes. It never says what: the tab takes that. */
export interface UiRequest { call: string; page: string }

/** Lines of Shakedown's docs (`GET /api/docs/read`). `lines`: the first and the last. `note`: set when the text isn't about Shakedown. */
export interface DocsExcerpt { file: string; lines: [number, number]; total_lines: number; note?: string; text: string }

/** A whole conversation. `ui`: what waits for a tab now. */
export interface SessionView { id: string; title: string; running: boolean; items: Item[]; usage: Usage; ui?: UiRequest[] }

export type AssistantEvent =
  | ({ type: 'session' } & SessionView)
  | { type: 'item'; item: Item }
  | { type: 'delta'; id: number; text: string }
  | { type: 'state'; running: boolean; title: string; usage?: Usage }
  | { type: 'ui'; requests: UiRequest[] };

// ------------------------------------------------------------ using the app

/** `free`: it can only change what is shown. `asks`: it needs the person's yes. */
export type ControlKind = 'free' | 'asks';

/** A control on the page, as the model is shown it. `near`: the text of its row or list item. */
export interface Control { ref: string; role: string; name: string; value: string; near: string; kind: ControlKind }

/** What a page reads. `dirty`: it has unsaved work. `cut`: there was more than fits. */
export interface Look { path: string; title: string; lines: string[]; controls: Control[]; dirty: boolean; cut: boolean }

export type StepDo = 'click' | 'fill' | 'choose' | 'press';
export interface Step { do: StepDo; value?: string; control: Control }

export type UiDo =
  | { look: Record<string, never> }
  | { open: { path: string } }
  // `path`: the look's path and query, as the page sent it, on which the steps or the control were planned.
  | { act: { steps: Step[]; path?: string } }
  | { point: { control?: Control; note: string; wait: boolean; path?: string } };

/** A request taken: what to do, whether the person agreed, and whether the card warned of unsaved work. */
export interface UiTake { do: UiDo; agreed: boolean; warned: boolean }

/** `done`: how many steps were done. `error`: a short sentence for the model. */
/** `done`: steps surely done. `tried`: whether the step that broke had begun; left out when that isn't known. */
export interface UiResult { look?: Look; done?: number; tried?: boolean; error?: string }

export interface SessionSummary { id: string; title: string; updated_at: string }

// ------------------------------------------------------------ the kit and the memory

/** A skill: how to do one kind of work. `from`: `built in`, `project` or `plugin <name>`. */
export interface KitSkill { name: string; description: string; from: string }
/** A subagent, with the tier it runs on and the tools it may use. */
export interface KitAgent extends KitSkill { tier: string; tools: string[] }
/** A file of the kit that was left out, and why. */
export interface KitProblem { path: string; problem: string }
/** The skills and subagents there are. `folder`: the project's folder on disk, if it has one. */
export interface Kit { folder: string | null; skills: KitSkill[]; agents: KitAgent[]; problems: KitProblem[] }

/** What the assistant keeps for the open project folder. `version` is 0 while nothing was kept; `folder` null while none is open. */
export interface Memory { folder: string | null; text: string; version: number }

// ------------------------------------------------------------ tool servers (MCP)

/** `http`: a URL, with a secret sent as a header. `stdio`: a program on this computer, with variables. */
export type Transport = 'http' | 'stdio';

/**
 * A tool server as shaked lists it: never its secret. `env`: the names of a program's variables,
 * whose values are the secret. `version` goes up with each change.
 */
export interface ToolServer {
  id: string; name: string; transport: Transport;
  url: string | null; header: string | null;
  command: string | null; args: string[]; env: string[];
  has_secret: boolean; version: number; created_at: string; updated_at: string;
}

/**
 * What adding or changing a server answers: the server as kept, and what in its settings may not
 * work as meant, such as an argument that looks like a relative path. Never a refusal. An older
 * shaked sends no `warnings`.
 */
export interface SavedServer extends ToolServer { warnings?: string[] }

/**
 * What adding or changing a server sends. A left-out `secret` or `env` keeps the saved one; an
 * empty one removes it. In `env`, `null` keeps that variable's saved value (only in a change, and
 * never with a new command line), and a saved name left out is removed. `version`: for a change,
 * the version it is based on.
 */
export interface ServerSettings {
  name: string; transport: Transport;
  url?: string; header?: string; secret?: string;
  command?: string; args?: string[]; env?: Record<string, string | null>;
  version?: number;
}

/** What a test found: the tools, and those left out with why; or why it couldn't connect. */
export type ServerTest =
  | { ok: true; tools: { name: string; description: string }[]; left_out?: string[] }
  | { ok: false; error: string };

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
