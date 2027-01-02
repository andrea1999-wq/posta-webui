export type AssistantScope =
  'mail:read' | 'mail:organize' | 'mail:draft' | 'mail:send' | 'calendar:read' | 'calendar:write';

/** An assistant that can use Posta (MCP). The token is only seen when created. */
export interface AssistantView {
  id: string;
  name: string;
  scopes: AssistantScope[];
  /** null = all mailboxes, future ones included. */
  accounts: string[] | null;
  createdAt: string;
  expiresAt: string | null;
  lastUsed: string | null;
  lastIp: string | null;
  /** The site it connected from by itself (OAuth); null if it uses a key. */
  site: string | null;
}

/** An assistant asking to be connected (GET /api/assistants/request). */
export interface AssistantRequest {
  name: string;
  /** The site that receives the permission. */
  site: string;
  /** False for a site that isn't one of the well-known assistants. */
  known: boolean;
  /** The permissions it asks for, among ours. */
  scopes: AssistantScope[];
  /** Where to go to tell it no. */
  refuse: string;
}

/** A line of the assistants' log (GET /api/assistants/activity). */
export interface AssistantEvent {
  id: number;
  at: string;
  assistant: string;
  tool: string;
  /** Names of the mailboxes touched; empty = no specific mailbox. */
  mailbox: string;
  /** Recipients of a send, or "action:how many". */
  detail: string;
  failed: boolean;
  times: number;
}

/** Help while writing, or a summary, asked to one's own assistant (POST /api/writing-help). */
export interface WritingHelpInput {
  accountId: string;
  /** `summary`: of the messages in `thread`. */
  task: 'reply' | 'improve' | 'summary';
  /** What there is so far. */
  written: string;
  /** What one wants, in a few words. */
  wish: string;
  about: { accountId: string; folder: string; uid: number; uidValidity: string } | null;
  /** From the oldest. */
  thread?: { accountId: string; folder: string; uid: number; uidValidity: string }[];
}
/** What to tell the assistant, and Claude's page with it already written. */
export interface WritingHelpAsked {
  id: string;
  prompt: string;
  url: string;
}
export interface WritingHelp {
  id: string;
  state: 'waiting' | 'read' | 'done';
  text: string;
  /** Which assistant answered. */
  by: string;
}
