import type { OauthProvider } from './mailboxes.js';

/** One owner, who can hand the server over; the managers are chosen by the owner. */
export type ServerRole = 'owner' | 'manager' | 'user';
/** 0: as much as they like. Null, in a single user: like everyone else. */
export interface UserLimits {
  accounts: number | null;
  /** Messages in a day. */
  sends: number | null;
  /** MB of mail kept ready on the server. */
  cache: number | null;
}
/** Someone on this server, as whoever manages it sees them (GET /api/users). */
export interface ServerUser {
  id: string;
  name: string;
  createdAt: string;
  /** Null: no device signed in. */
  lastSeen: string | null;
  twoFactor: boolean;
  role: ServerRole;
  me: boolean;
  accounts: number;
  /** Today. */
  sends: number;
  /** In bytes. */
  cache: number;
  /** What applies to them. */
  limits: UserLimits;
  /** What was chosen for them alone. */
  ownLimits: UserLimits;
}
export interface ServerUsers {
  users: ServerUser[];
  /** Not used yet. The link itself is only seen when created. */
  invites: { id: string; note: string; createdAt: string; expiresAt: string }[];
  /** For whoever has none of their own. */
  limits: UserLimits;
}

/** Which version the server is, and the newer one if there is (GET /api/server/version, only for whoever manages it). */
export interface ServerVersion {
  version: string;
  /** Whether it asks GitHub once a day. */
  check: boolean;
  checkedAt: string | null;
  newer: string | null;
  notes: string;
}

/** The app registered with Google or Microsoft by the server's manager (GET /api/server/oauth). */
export interface ServerOauth {
  provider: OauthProvider;
  /** Null: there isn't one yet. */
  clientId: string | null;
  /** Comes from the server's configuration: can't be changed from here. */
  fixed: boolean;
  /** The address Google or Microsoft must return to. */
  redirect: string;
}

/** Login options shown on the sign-in page (GET /auth/methods). */
export interface AuthMethods {
  password: boolean;
  /** A new password account can be created right now. */
  registration: boolean;
  /** The first user needs the startup code written in the server's log. */
  registrationCode: boolean;
  /** Someone created a passkey: one can sign in with fingerprint, face or PIN. */
  passkey: boolean;
  oidc: { label: string } | null;
  dev: boolean;
}

export interface Passkey {
  id: string;
  name: string;
  createdAt: string;
  lastUsed: string | null;
}

/** An open session (GET /api/sessions). */
export interface DeviceSession {
  id: string;
  current: boolean;
  createdAt: string;
  lastUsed: string;
  userAgent: string;
  ip: string;
}

export interface OauthState {
  state: 'wait' | 'done' | 'error';
  accountId?: string;
  /** Connected, but with a limit: for example it can't send. */
  warning?: string | null;
  error?: string;
}

/** What happened to the viewer's account access. */
export interface SecurityEvent {
  id: number;
  at: string;
  kind: string;
  failed: boolean;
  ip: string;
  userAgent: string;
  detail: string;
}
