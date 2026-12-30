export type AssistantScope = 'mail:read' | 'mail:organize' | 'mail:draft' | 'mail:send' | 'calendar:read' | 'calendar:write';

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

/** Help while writing, asked to one's own assistant (POST /api/writing-help). */
export interface WritingHelpInput {
  accountId: string;
  task: 'reply' | 'improve';
  /** What there is so far. */
  written: string;
  /** What one wants, in a few words. */
  wish: string;
  about: { accountId: string; folder: string; uid: number; uidValidity: string } | null;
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
