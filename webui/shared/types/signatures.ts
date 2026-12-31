/** A mailbox's signatures, by id: '' for none, null to do as for all the mailboxes. */
export interface SignatureChoice {
  fresh: string | null;
  /** Replies and forwards. */
  reply: string | null;
}
export interface SignatureUse {
  /** "-- " above the signature. */
  line: boolean;
  /** How wide the pictures of a signature are kept, in pixels; 0: as they are. */
  photo: number;
  /** By mailbox; '' is for all of them. */
  boxes: Record<string, SignatureChoice>;
}

export interface SignatureInput {
  /** Only its owner sees it. */
  name: string;
  /** Pictures included, as `data:`. */
  html: string;
  /** The only mailbox it is for; null: all of them. */
  accountId: string | null;
  /** Not a signature: something to start new ones from. */
  template: boolean;
  /** What it was made with, to change it later. */
  design: SignatureDesign | null;
}
export interface Signature extends SignatureInput {
  id: string;
}

export interface SignatureDesign {
  details?: SignatureDetails;
  style?: SignatureStyle;
  social?: SocialSet;
}
export interface SignatureDetails {
  greeting: string;
  name: string;
  role: string;
  company: string;
  phone: string;
  email: string;
  site: string;
  address: string;
}
export interface SignatureStyle {
  layout: string;
  /** Of the name and the lines. */
  color: string;
  /** One of the editor's, or '' for the plain one. */
  font: string;
  /** Pixels. */
  size: number;
  photo: number;
}
export interface SocialLink {
  /** One of `NETWORKS`, or 'own' with a picture of one's own. */
  kind: string;
  /** As it was typed: a name, a number or an address. */
  to: string;
  title?: string;
  icon?: string;
}
export interface SocialSet {
  links: SocialLink[];
  shape: 'circle' | 'square' | 'plain';
  /** '' for each one's own colour. */
  color: string;
  /** Pixels. */
  size: number;
  gap: number;
}

/** A signature decided by whoever manages the server, put in while a message leaves (GET /api/office). */
export interface OfficeSignatureInput {
  name: string;
  on: boolean;
  /** With `{{nome}}`, `{{ruolo}}`… in place of the details of who writes. */
  html: string;
  design: SignatureDesign | null;
  /** In place of the writer's own, or under it. */
  place: 'instead' | 'below';
  /** Addresses and `@domains` it's for; never empty. */
  senders: string[];
  except: string[];
  /** `inside`: all the recipients are of the writer's domain. */
  towards: 'all' | 'inside' | 'outside';
  /** `reply`: replies and forwards. */
  kind: 'all' | 'fresh' | 'reply';
  /** First and last day, 2026-12-31. */
  from: string | null;
  until: string | null;
  /** Its links go through the server, which counts how often they are followed. */
  clicks: boolean;
}
export interface OfficeSignature extends OfficeSignatureInput {
  id: string;
}
export type OfficeField = 'name' | 'role' | 'department' | 'company' | 'phone' | 'mobile' | 'website' | 'address';
/** By address. */
export type OfficePeople = Record<string, Partial<Record<OfficeField, string>>>;
export interface Office {
  signatures: OfficeSignature[];
  people: OfficePeople;
}
/** How often the links of those signatures are followed (GET /api/office/clicks): only numbers, never who. */
export interface OfficeClicks {
  /** First of the recent days, and how many they are. */
  since: string;
  days: number;
  signatures: {
    id: string;
    name: string;
    counting: boolean;
    sent: number;
    links: { url: string; total: number; recent: number }[];
    days: { day: string; clicks: number }[];
  }[];
}
/** For whoever writes from a mailbox: the names of those that will be added. */
export interface OfficeMine {
  instead: string[];
  below: string[];
}
