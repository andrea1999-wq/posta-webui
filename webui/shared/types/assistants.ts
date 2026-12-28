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
