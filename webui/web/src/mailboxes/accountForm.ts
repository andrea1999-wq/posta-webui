import type { AccountDefaults, AccountInput, OauthProvider, TlsMode } from '../../../shared/types';
import { suggestColor } from '../core/util';
import { tr } from '../core/language';

export const NAMES: Record<OauthProvider, string> = { google: 'Google', microsoft: 'Microsoft' };

type Server = { host: string; port: number; tls: TlsMode };

export interface Provider {
  id: string;
  name: string;
  domains: string[];
  imap?: Server;
  smtp?: Server;
  /** Signs in on Google's or Microsoft's site. If servers are given too, a password remains possible. */
  oauth?: OauthProvider;
  /** Save a copy in Sent: no if the service already does. */
  appendSent: boolean;
  /** The user name is only the part before the @. */
  withoutDomain?: boolean;
  /** Needs a password created on purpose, not the usual one. */
  forApp?: boolean;
  note?: string;
  link?: string;
  /** Can't work with mail programs: the reason. */
  closed?: string;
  /** Among the buttons; the others are in the list. */
  primary?: boolean;
}

const tls = (host: string, port: number): Server => ({ host, port, tls: 'tls' });
const starttls = (host: string, port: number): Server => ({ host, port, tls: 'starttls' });
const activate = tr`Prima va acceso l’accesso IMAP nelle impostazioni della casella, sul sito.`;

/** Poste refuses the website's password in mail programs. */
const postePec = tr`Serve la “password per client”, non quella del sito: si crea nella dashboard della PEC, in “Password per accesso da client”. Dopo 90 giorni va rifatta.`;

/** Yahoo's addresses around the world, the same for mail and calendar. Not yahoo.co.jp: it's another company, with its own servers. */
export const YAHOO = [
  'yahoo.com',
  'yahoo.it',
  'yahoo.de',
  'yahoo.fr',
  'yahoo.es',
  'yahoo.co.uk',
  'ymail.com',
  'rocketmail.com',
  'myyahoo.com',
  ...['at', 'be', 'ca', 'cz', 'dk', 'fi', 'gr', 'hu', 'ie', 'in', 'nl', 'no', 'pl', 'pt', 'ro', 'se'].map(
    (p) => `yahoo.${p}`,
  ),
  ...['id', 'in', 'nz', 'th', 'za'].map((p) => `yahoo.co.${p}`),
  ...['ar', 'au', 'br', 'hk', 'mx', 'ph', 'sg', 'tr', 'tw', 'vn'].map((p) => `yahoo.com.${p}`),
];

/** The services with their servers ready. Those without `domains` host other people's domains. */
export const PROVIDERS: Provider[] = [
  {
    id: 'gmail',
    name: 'Gmail',
    primary: true,
    oauth: 'google',
    domains: ['gmail.com', 'googlemail.com'],
    imap: tls('imap.gmail.com', 993),
    smtp: tls('smtp.gmail.com', 465),
    appendSent: false,
    forApp: true,
    note: tr`Serve una “password per le app”, con la verifica in due passaggi di Google attiva. Quella normale non funziona.`,
    link: 'https://myaccount.google.com/apppasswords',
  },
  {
    id: 'outlook',
    name: tr`Outlook e Hotmail`,
    primary: true,
    oauth: 'microsoft',
    appendSent: false,
    domains: [
      'outlook.com',
      'outlook.it',
      'outlook.de',
      'outlook.fr',
      'outlook.es',
      'hotmail.com',
      'hotmail.it',
      'hotmail.de',
      'hotmail.fr',
      'hotmail.es',
      'hotmail.co.uk',
      'live.com',
      'live.it',
      'live.de',
      'live.fr',
      'msn.com',
    ],
  },
  { id: 'm365', name: 'Microsoft 365', primary: true, oauth: 'microsoft', appendSent: false, domains: [] },
  {
    id: 'icloud',
    name: 'iCloud',
    primary: true,
    domains: ['icloud.com', 'me.com', 'mac.com'],
    imap: tls('imap.mail.me.com', 993),
    smtp: starttls('smtp.mail.me.com', 587),
    appendSent: true,
    forApp: true,
    note: tr`Serve una password specifica per le app.`,
    link: 'https://account.apple.com',
  },
  {
    id: 'yahoo',
    name: 'Yahoo',
    primary: true,
    domains: YAHOO,
    imap: tls('imap.mail.yahoo.com', 993),
    smtp: tls('smtp.mail.yahoo.com', 465),
    appendSent: true,
    forApp: true,
    note: tr`Serve una password per le app.`,
    link: 'https://login.yahoo.com/account/security',
  },
  {
    id: 'libero',
    name: 'Libero',
    primary: true,
    domains: ['libero.it', 'iol.it', 'inwind.it', 'blu.it'],
    imap: tls('imapmail.libero.it', 993),
    smtp: tls('smtp.libero.it', 465),
    appendSent: true,
    note: tr`Con la verifica in due passaggi attiva serve una password specifica per le app.`,
  },
  {
    id: 'aruba',
    name: 'Aruba',
    primary: true,
    domains: [],
    imap: tls('imaps.aruba.it', 993),
    smtp: tls('smtps.aruba.it', 465),
    appendSent: true,
    note: tr`Per le caselle dei domini Aruba. La PEC ha un altro server: è nell’elenco.`,
  },
  {
    id: 'infomaniak',
    name: 'Infomaniak',
    primary: true,
    domains: ['ik.me', 'ikmail.com', 'etik.com'],
    imap: tls('mail.infomaniak.com', 993),
    smtp: tls('mail.infomaniak.com', 465),
    appendSent: true,
  },
  {
    id: 'gmx',
    name: 'GMX',
    primary: true,
    domains: ['gmx.de', 'gmx.net', 'gmx.at', 'gmx.ch', 'gmx.eu', 'gmx.org', 'gmx.info'],
    imap: tls('imap.gmx.net', 993),
    smtp: tls('mail.gmx.net', 465),
    appendSent: true,
    note: activate,
  },
  {
    id: 'webde',
    name: 'WEB.DE',
    primary: true,
    domains: ['web.de'],
    imap: tls('imap.web.de', 993),
    smtp: tls('smtp.web.de', 465),
    appendSent: true,
    withoutDomain: true,
    note: activate,
  },
  {
    id: 'ovh',
    name: 'OVH',
    primary: true,
    domains: [],
    imap: tls('ssl0.ovh.net', 993),
    smtp: tls('ssl0.ovh.net', 465),
    appendSent: true,
    note: tr`Per le caselle dei domini OVH (MX Plan). Email Pro ed Exchange hanno un altro server: scrivilo a mano.`,
  },

  {
    id: 'alice',
    name: 'Alice',
    domains: ['alice.it'],
    imap: starttls('in.alice.it', 143),
    smtp: starttls('out.alice.it', 587),
    appendSent: true,
  },
  {
    id: 'aol',
    name: 'AOL',
    domains: ['aol.com', 'aol.de', 'aol.it'],
    imap: tls('imap.aol.com', 993),
    smtp: tls('smtp.aol.com', 465),
    appendSent: true,
    forApp: true,
    note: tr`Serve una password per le app, dalla pagina di sicurezza di AOL.`,
  },
  {
    id: 'arubapec',
    name: 'Aruba PEC',
    domains: ['pec.it', 'arubapec.it'],
    imap: tls('imaps.pec.aruba.it', 993),
    smtp: tls('smtps.pec.aruba.it', 465),
    appendSent: true,
  },
  {
    id: 'fastmail',
    name: 'Fastmail',
    domains: ['fastmail.com', 'fastmail.fm'],
    imap: tls('imap.fastmail.com', 993),
    smtp: tls('smtp.fastmail.com', 465),
    appendSent: true,
    forApp: true,
    note: tr`Serve una password per le app, da “Privacy & Security”.`,
  },
  {
    id: 'freenet',
    name: 'Freenet',
    domains: ['freenet.de'],
    imap: tls('mx.freenet.de', 993),
    smtp: tls('mx.freenet.de', 465),
    appendSent: true,
  },
  {
    id: 'ionos',
    name: tr`IONOS (Italia)`,
    domains: [],
    imap: tls('imap.ionos.it', 993),
    smtp: tls('smtp.ionos.it', 465),
    appendSent: true,
  },
  {
    id: 'ionosde',
    name: tr`IONOS (Germania)`,
    domains: [],
    imap: tls('imap.ionos.de', 993),
    smtp: tls('smtp.ionos.de', 465),
    appendSent: true,
  },
  {
    id: 'mailbox',
    name: 'mailbox.org',
    domains: ['mailbox.org'],
    imap: tls('imap.mailbox.org', 993),
    smtp: tls('smtp.mailbox.org', 465),
    appendSent: true,
  },
  {
    id: 'postecert',
    name: 'Poste PEC (postecert.it)',
    domains: ['postecert.it', 'ecp.postecert.it', 'postemail.postecert.it', 'pcert.postecert.it'],
    imap: tls('mail.postecert.it', 993),
    smtp: tls('mail.postecert.it', 465),
    appendSent: true,
    note: postePec,
  },
  {
    id: 'postecertifica',
    name: 'Poste PEC (postecertifica.it)',
    domains: ['postecertifica.it'],
    imap: tls('mail.postecertifica.it', 993),
    smtp: tls('mail.postecertifica.it', 465),
    appendSent: true,
    note: postePec,
  },
  {
    id: 'posteo',
    name: 'Posteo',
    domains: ['posteo.de', 'posteo.net', 'posteo.eu'],
    imap: tls('posteo.de', 993),
    smtp: tls('posteo.de', 465),
    appendSent: true,
  },
  {
    id: 'strato',
    name: 'Strato',
    domains: [],
    imap: tls('imap.strato.de', 993),
    smtp: tls('smtp.strato.de', 465),
    appendSent: true,
  },
  {
    id: 'tonline',
    name: 'T-Online',
    domains: ['t-online.de', 'magenta.de'],
    imap: tls('secureimap.t-online.de', 993),
    smtp: tls('securesmtp.t-online.de', 465),
    appendSent: true,
    note: tr`Serve la “Passwort für E-Mail-Programme”, diversa da quella del sito.`,
  },
  {
    id: 'tim',
    name: 'TIM',
    domains: ['tim.it'],
    imap: starttls('imap.tim.it', 143),
    smtp: starttls('smtp.tim.it', 587),
    appendSent: true,
  },
  {
    id: 'tiscali',
    name: 'Tiscali',
    domains: ['tiscali.it'],
    imap: tls('imap.tiscali.it', 993),
    smtp: tls('smtp.tiscali.it', 465),
    appendSent: true,
  },
  {
    id: 'virgilio',
    name: 'Virgilio',
    domains: ['virgilio.it'],
    imap: tls('in.virgilio.it', 993),
    smtp: tls('out.virgilio.it', 465),
    appendSent: true,
  },
  {
    id: 'zoho',
    name: tr`Zoho (Europa)`,
    domains: ['zohomail.eu'],
    imap: tls('imap.zoho.eu', 993),
    smtp: tls('smtp.zoho.eu', 465),
    appendSent: false,
    note: activate,
  },
  {
    id: 'zohocom',
    name: tr`Zoho (Stati Uniti)`,
    domains: ['zohomail.com', 'zoho.com'],
    imap: tls('imap.zoho.com', 993),
    smtp: tls('smtp.zoho.com', 465),
    appendSent: false,
    note: activate,
  },
];

const M365 = PROVIDERS.find((f) => f.id === 'm365')!;

/** The service recognised from the address's domain, if it's one of the ready ones. */
export function providerOf(email: string): Provider | null {
  const domain = email.split('@')[1]?.trim().toLowerCase();
  return (domain && PROVIDERS.find((f) => f.domains.includes(domain))) || null;
}

/** The service using this server: recognisable even behind one's own domain. */
export function providerOfServer(host: string): Provider | null {
  const h = host.toLowerCase();
  if (/(^|\.)(outlook|office365|office|hotmail|live)\.com$/.test(h)) return M365;
  return PROVIDERS.find((f) => f.imap?.host === h) ?? null;
}

/** Where one can't sign in from yet. */
export const missing = (signIns: OauthProvider[]): OauthProvider[] =>
  (Object.keys(NAMES) as OauthProvider[]).filter((c) => !signIns.includes(c));
/** First-start setup is offered only once per device: afterwards it stays in the settings. */
const VIEW = 'posta-accessi-visti';
export const firstView = (): boolean => localStorage.getItem(VIEW) === '1';
export const markViewed = (): void => localStorage.setItem(VIEW, '1');
export const idMicrosoft = (s: string): boolean => /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(s.trim());
/** The JSON file of a "Web application" client, exactly as Google gives it. */
export function readGoogle(text: string, returnUrl: string): { id: string; secret: string } | { error: string } {
  let web: { client_id?: unknown; client_secret?: unknown; redirect_uris?: unknown } | undefined;
  try {
    web = (JSON.parse(text) as { web?: typeof web } | null)?.web;
  } catch {
    // Not JSON: the message below says so.
  }
  if (typeof web?.client_id !== 'string' || typeof web.client_secret !== 'string')
    return { error: tr`Non è il file giusto: serve il JSON di un client «Applicazione web», con il segreto.` };
  if (!Array.isArray(web.redirect_uris) || !web.redirect_uris.includes(returnUrl))
    return {
      error: tr`In questo client manca l'URI di reindirizzamento ${returnUrl}: aggiungilo su Google e scarica di nuovo il file.`,
    };
  return { id: web.client_id, secret: web.client_secret };
}

/** The service as it can be used here: without signing in on the site the password remains, if any. */
export function withSignIns(f: Provider, signIns: OauthProvider[]): Provider {
  if (!f.oauth || signIns.includes(f.oauth)) return f;
  const { oauth, ...without } = f;
  return f.imap
    ? without
    : {
        ...without,
        closed: tr`${f.name} fa entrare solo dal sito di ${NAMES[oauth]}, e su questo server non è ancora possibile.`,
      };
}

export const fullAddress = (email: string) => /^[^\s@]+@[^\s@]+\.[^\s@.]{2,}$/.test(email.trim());

/** Fills in the servers, keeping what is already written. */
export function withServer(
  v: AccountInput,
  imap: Server & { user?: string },
  smtp: Server & { user?: string },
  appendSent: boolean,
): AccountInput {
  // A password typed for another service must not end up at this one.
  const hostChanged = v.imap.host !== '' && v.imap.host !== imap.host;
  return {
    ...v,
    appendSent,
    imap: { ...v.imap, ...imap, user: imap.user ?? v.email, password: hostChanged ? '' : v.imap.password },
    smtp: { ...v.smtp, ...smtp, user: smtp.user ?? v.email, password: hostChanged ? '' : v.smtp.password },
  };
}

/** The form filled with the chosen service's servers. */
export function withProvider(v: AccountInput, f: Provider): AccountInput {
  if (!f.imap || !f.smtp) return v;
  const user = f.withoutDomain ? v.email.split('@')[0]! : v.email;
  return withServer(v, { ...f.imap, user }, { ...f.smtp, user }, f.appendSent);
}

/** A new account's form, starting from the server's defaults, in a colour unlike those of the other mailboxes. */
export function newAccountInput(used: string[], defaults: AccountDefaults): AccountInput {
  return {
    name: defaults.name,
    displayName: defaults.displayName,
    email: defaults.email,
    color: suggestColor(used),
    imap: { ...defaults.imap, password: '' },
    smtp: { ...defaults.smtp, password: '' },
    appendSent: true,
  };
}
