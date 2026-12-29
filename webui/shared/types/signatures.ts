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
