export type TlsMode = 'tls' | 'starttls' | 'none';

export interface AccountInput {
  name: string;
  displayName: string;
  email: string;
  color: string;
  imap: { host: string; port: number; tls: TlsMode; user: string; password?: string };
  smtp: { host: string; port: number; tls: TlsMode; user: string; password?: string };
  appendSent: boolean;
}

export type OauthProvider = 'google' | 'microsoft';

/** Account as returned to the browser. Never contains passwords. */
export interface AccountView {
  id: string;
  name: string;
  displayName: string;
  email: string;
  color: string;
  imap: { host: string; port: number; tls: TlsMode; user: string };
  smtp: { host: string; port: number; tls: TlsMode; user: string };
  appendSent: boolean;
  /** Signs in on Google's or Microsoft's site, without a password. */
  oauth: OauthProvider | null;
}

/**
 * What the "Add account" form starts with for this user: the admin's defaults with tokens such as
 * {username} already filled in. Fields without a default are empty.
 */
/** Servers found from the address alone (server/src/mail/discover.rs). */
export interface DiscoveredServers {
  imap: { host: string; port: number; tls: TlsMode; user: string };
  smtp: { host: string; port: number; tls: TlsMode; user: string };
  source: 'domain' | 'thunderbird' | 'dns' | 'guess';
  /** The server belongs to another domain and only DNS says so: the reader must check it. */
  check: boolean;
  /** The service no longer accepts passwords from mail programs. */
  oauthOnly: boolean;
}

export interface AccountDefaults {
  name: string;
  displayName: string;
  email: string;
  imap: { host: string; port: number; tls: TlsMode; user: string };
  smtp: { host: string; port: number; tls: TlsMode; user: string };
  /**
   * The admin set a default password. It never reaches the browser: a blank password on a new
   * account is replaced by it on the server, but only while the server is the default one.
   */
  password: boolean;
}

export type SpecialUse = 'inbox' | 'sent' | 'drafts' | 'trash' | 'archive' | 'junk' | 'all' | 'flagged' | 'snoozed';

export interface FolderView {
  path: string;
  name: string;
  delimiter: string;
  parentPath: string;
  specialUse: SpecialUse | null;
  selectable: boolean;
  unread: number | null;
  total: number | null;
}

export interface AccountFolders {
  accountId: string;
  folders: FolderView[];
  error?: string;
}

export interface Address {
  name: string;
  address: string;
  /** Version of the sender's picture, empty if there is none; missing if the server hasn't looked yet. */
  photo?: string;
}

/** An export or import of a mailbox: running, or its latest outcome. */
export interface Transfer {
  id: string;
  kind: 'export' | 'import';
  accountId: string;
  /** File name. */
  name: string;
  state: 'running' | 'done' | 'failed' | 'cancelled';
  error: string | null;
  done: number;
  /** Already there. */
  skipped: number;
  failed: number;
  folder: string;
  percent: number;
}
