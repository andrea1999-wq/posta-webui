import type { AccountDefaults, AccountInput, OauthProvider, TlsMode } from '../../shared/types';
import { ACCOUNT_COLORS } from './util';
import { tr } from './lingua';

export const NOMI: Record<OauthProvider, string> = { google: 'Google', microsoft: 'Microsoft' };

type Server = { host: string; port: number; tls: TlsMode };

export interface Fornitore {
  id: string;
  nome: string;
  domini: string[];
  imap?: Server;
  smtp?: Server;
  /** Si entra dal sito di Google o Microsoft. Se ci sono anche i server, resta possibile la password. */
  oauth?: OauthProvider;
  /** Salvare una copia in Inviati: no se lo fa già il servizio. */
  appendSent: boolean;
  /** Il nome utente è solo la parte prima della @. */
  senzaDominio?: boolean;
  /** Serve una password creata apposta, non quella solita. */
  perApp?: boolean;
  nota?: string;
  link?: string;
  /** Con i programmi di posta non può funzionare: il motivo. */
  chiuso?: string;
  /** Fra i pulsanti; gli altri stanno nell'elenco. */
  principale?: boolean;
}

const tls = (host: string, port: number): Server => ({ host, port, tls: 'tls' });
const starttls = (host: string, port: number): Server => ({ host, port, tls: 'starttls' });
const attiva = tr`Prima va acceso l’accesso IMAP nelle impostazioni della casella, sul sito.`;

/** I servizi con i server già pronti. Quelli senza `domini` ospitano i domini degli altri. */
export const FORNITORI: Fornitore[] = [
  {
    id: 'gmail', nome: 'Gmail', principale: true, oauth: 'google', domini: ['gmail.com', 'googlemail.com'],
    imap: tls('imap.gmail.com', 993), smtp: tls('smtp.gmail.com', 465), appendSent: false, perApp: true,
    nota: tr`Serve una “password per le app”, con la verifica in due passaggi di Google attiva. Quella normale non funziona.`, link: 'https://myaccount.google.com/apppasswords',
  },
  { id: 'outlook', nome: tr`Outlook e Hotmail`, principale: true, oauth: 'microsoft', appendSent: false,
    domini: ['outlook.com', 'outlook.it', 'outlook.de', 'outlook.fr', 'outlook.es', 'hotmail.com', 'hotmail.it', 'hotmail.de', 'hotmail.fr', 'hotmail.es', 'hotmail.co.uk', 'live.com', 'live.it', 'live.de', 'live.fr', 'msn.com'] },
  { id: 'm365', nome: 'Microsoft 365', principale: true, oauth: 'microsoft', appendSent: false, domini: [] },
  {
    id: 'icloud', nome: 'iCloud', principale: true, domini: ['icloud.com', 'me.com', 'mac.com'],
    imap: tls('imap.mail.me.com', 993), smtp: starttls('smtp.mail.me.com', 587), appendSent: true, perApp: true,
    nota: tr`Serve una password specifica per le app.`, link: 'https://account.apple.com',
  },
  {
    id: 'yahoo', nome: 'Yahoo', principale: true, domini: ['yahoo.com', 'yahoo.it', 'yahoo.de', 'yahoo.fr', 'yahoo.es', 'yahoo.co.uk', 'ymail.com', 'rocketmail.com'],
    imap: tls('imap.mail.yahoo.com', 993), smtp: tls('smtp.mail.yahoo.com', 465), appendSent: true, perApp: true,
    nota: tr`Serve una password per le app.`, link: 'https://login.yahoo.com/account/security',
  },
  { id: 'libero', nome: 'Libero', principale: true, domini: ['libero.it', 'iol.it', 'inwind.it', 'blu.it'], imap: tls('imapmail.libero.it', 993), smtp: tls('smtp.libero.it', 465), appendSent: true, nota: tr`Con la verifica in due passaggi attiva serve una password specifica per le app.` },
  { id: 'aruba', nome: 'Aruba', principale: true, domini: [], imap: tls('imaps.aruba.it', 993), smtp: tls('smtps.aruba.it', 465), appendSent: true, nota: tr`Per le caselle dei domini Aruba. La PEC ha un altro server: è nell’elenco.` },
  { id: 'infomaniak', nome: 'Infomaniak', principale: true, domini: ['ik.me', 'ikmail.com', 'etik.com'], imap: tls('mail.infomaniak.com', 993), smtp: tls('mail.infomaniak.com', 465), appendSent: true },
  { id: 'gmx', nome: 'GMX', principale: true, domini: ['gmx.de', 'gmx.net', 'gmx.at', 'gmx.ch', 'gmx.eu', 'gmx.org', 'gmx.info'], imap: tls('imap.gmx.net', 993), smtp: tls('mail.gmx.net', 465), appendSent: true, nota: attiva },
  { id: 'webde', nome: 'WEB.DE', principale: true, domini: ['web.de'], imap: tls('imap.web.de', 993), smtp: tls('smtp.web.de', 465), appendSent: true, senzaDominio: true, nota: attiva },
  { id: 'ovh', nome: 'OVH', principale: true, domini: [], imap: tls('ssl0.ovh.net', 993), smtp: tls('ssl0.ovh.net', 465), appendSent: true, nota: tr`Per le caselle dei domini OVH (MX Plan). Email Pro ed Exchange hanno un altro server: scrivilo a mano.` },

  { id: 'alice', nome: 'Alice', domini: ['alice.it'], imap: starttls('in.alice.it', 143), smtp: starttls('out.alice.it', 587), appendSent: true },
  { id: 'aol', nome: 'AOL', domini: ['aol.com', 'aol.de', 'aol.it'], imap: tls('imap.aol.com', 993), smtp: tls('smtp.aol.com', 465), appendSent: true, perApp: true, nota: tr`Serve una password per le app, dalla pagina di sicurezza di AOL.` },
  { id: 'arubapec', nome: 'Aruba PEC', domini: ['pec.it', 'arubapec.it'], imap: tls('imaps.pec.aruba.it', 993), smtp: tls('smtps.pec.aruba.it', 465), appendSent: true },
  { id: 'fastmail', nome: 'Fastmail', domini: ['fastmail.com', 'fastmail.fm'], imap: tls('imap.fastmail.com', 993), smtp: tls('smtp.fastmail.com', 465), appendSent: true, perApp: true, nota: tr`Serve una password per le app, da “Privacy & Security”.` },
  { id: 'freenet', nome: 'Freenet', domini: ['freenet.de'], imap: tls('mx.freenet.de', 993), smtp: tls('mx.freenet.de', 465), appendSent: true },
  { id: 'ionos', nome: tr`IONOS (Italia)`, domini: [], imap: tls('imap.ionos.it', 993), smtp: tls('smtp.ionos.it', 465), appendSent: true },
  { id: 'ionosde', nome: tr`IONOS (Germania)`, domini: [], imap: tls('imap.ionos.de', 993), smtp: tls('smtp.ionos.de', 465), appendSent: true },
  { id: 'mailbox', nome: 'mailbox.org', domini: ['mailbox.org'], imap: tls('imap.mailbox.org', 993), smtp: tls('smtp.mailbox.org', 465), appendSent: true },
  { id: 'posteo', nome: 'Posteo', domini: ['posteo.de', 'posteo.net', 'posteo.eu'], imap: tls('posteo.de', 993), smtp: tls('posteo.de', 465), appendSent: true },
  { id: 'proton', nome: 'Proton Mail', domini: ['proton.me', 'protonmail.com', 'pm.me'], appendSent: false, chiuso: tr`Proton non lascia entrare i programmi di posta: serve il suo Bridge, che gira solo sul computer. Da un server come Posta non si può collegare.` },
  { id: 'strato', nome: 'Strato', domini: [], imap: tls('imap.strato.de', 993), smtp: tls('smtp.strato.de', 465), appendSent: true },
  { id: 'tonline', nome: 'T-Online', domini: ['t-online.de', 'magenta.de'], imap: tls('secureimap.t-online.de', 993), smtp: tls('securesmtp.t-online.de', 465), appendSent: true, nota: tr`Serve la “Passwort für E-Mail-Programme”, diversa da quella del sito.` },
  { id: 'tim', nome: 'TIM', domini: ['tim.it'], imap: starttls('imap.tim.it', 143), smtp: starttls('smtp.tim.it', 587), appendSent: true },
  { id: 'tiscali', nome: 'Tiscali', domini: ['tiscali.it'], imap: tls('imap.tiscali.it', 993), smtp: tls('smtp.tiscali.it', 465), appendSent: true },
  { id: 'virgilio', nome: 'Virgilio', domini: ['virgilio.it'], imap: tls('in.virgilio.it', 993), smtp: tls('out.virgilio.it', 465), appendSent: true },
  { id: 'zoho', nome: tr`Zoho (Europa)`, domini: ['zohomail.eu'], imap: tls('imap.zoho.eu', 993), smtp: tls('smtp.zoho.eu', 465), appendSent: false, nota: attiva },
  { id: 'zohocom', nome: tr`Zoho (Stati Uniti)`, domini: ['zohomail.com', 'zoho.com'], imap: tls('imap.zoho.com', 993), smtp: tls('smtp.zoho.com', 465), appendSent: false, nota: attiva },
];

const M365 = FORNITORI.find((f) => f.id === 'm365')!;

/** Il servizio riconosciuto dal dominio dell'indirizzo, se è uno di quelli pronti. */
export function fornitoreDi(email: string): Fornitore | null {
  const dominio = email.split('@')[1]?.trim().toLowerCase();
  return (dominio && FORNITORI.find((f) => f.domini.includes(dominio))) || null;
}

/** Il servizio che usa questo server: lo si riconosce anche dietro un dominio proprio. */
export function fornitoreDelServer(host: string): Fornitore | null {
  const h = host.toLowerCase();
  if (/(^|\.)(outlook|office365|office|hotmail|live)\.com$/.test(h)) return M365;
  return FORNITORI.find((f) => f.imap?.host === h) ?? null;
}

/** Da dove non si può ancora entrare. */
export const mancanti = (accessi: OauthProvider[]): OauthProvider[] => (Object.keys(NOMI) as OauthProvider[]).filter((c) => !accessi.includes(c));
/** La preparazione del primo avvio si propone una volta sola per dispositivo: poi resta nelle impostazioni. */
const VISTA = 'posta-accessi-visti';
export const primaVista = (): boolean => localStorage.getItem(VISTA) === '1';
export const segnaVista = (): void => localStorage.setItem(VISTA, '1');
export const idMicrosoft = (s: string): boolean => /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(s.trim());
/** Il file JSON di un client "Applicazione web", così come lo dà Google. */
export function leggiGoogle(testo: string, ritorno: string): { id: string; segreto: string } | { errore: string } {
  let web: { client_id?: unknown; client_secret?: unknown; redirect_uris?: unknown } | undefined;
  try {
    web = (JSON.parse(testo) as { web?: typeof web } | null)?.web;
  } catch {
    // Non è JSON: lo dice il messaggio qui sotto.
  }
  if (typeof web?.client_id !== 'string' || typeof web.client_secret !== 'string') return { errore: tr`Non è il file giusto: serve il JSON di un client «Applicazione web», con il segreto.` };
  if (!Array.isArray(web.redirect_uris) || !web.redirect_uris.includes(ritorno)) return { errore: tr`In questo client manca l'URI di reindirizzamento ${ritorno}: aggiungilo su Google e scarica di nuovo il file.` };
  return { id: web.client_id, segreto: web.client_secret };
}

/** Il servizio come si può usare qui: senza l'accesso dal sito resta la password, se c'è. */
export function conAccessi(f: Fornitore, accessi: OauthProvider[]): Fornitore {
  if (!f.oauth || accessi.includes(f.oauth)) return f;
  const { oauth, ...senza } = f;
  return f.imap ? senza : { ...senza, chiuso: tr`${f.nome} fa entrare solo dal sito di ${NOMI[oauth]}, e su questo server non è ancora possibile.` };
}

export const indirizzoIntero = (email: string) => /^[^\s@]+@[^\s@]+\.[^\s@.]{2,}$/.test(email.trim());

/** Mette i server, tenendo quello che è già scritto. */
export function conServer(v: AccountInput, imap: Server & { user?: string }, smtp: Server & { user?: string }, appendSent: boolean): AccountInput {
  // Una password scritta per un altro servizio non deve finire a questo.
  const via = v.imap.host !== '' && v.imap.host !== imap.host;
  return {
    ...v,
    appendSent,
    imap: { ...v.imap, ...imap, user: imap.user ?? v.email, password: via ? '' : v.imap.password },
    smtp: { ...v.smtp, ...smtp, user: smtp.user ?? v.email, password: via ? '' : v.smtp.password },
  };
}

/** Il modulo riempito con i server del servizio scelto. */
export function conFornitore(v: AccountInput, f: Fornitore): AccountInput {
  if (!f.imap || !f.smtp) return v;
  const user = f.senzaDominio ? v.email.split('@')[0]! : v.email;
  return conServer(v, { ...f.imap, user }, { ...f.smtp, user }, f.appendSent);
}

/** A new account's form, starting from the server's defaults. */
export function newAccountInput(n: number, defaults: AccountDefaults): AccountInput {
  return {
    name: defaults.name,
    displayName: defaults.displayName,
    email: defaults.email,
    color: ACCOUNT_COLORS[n % ACCOUNT_COLORS.length]!,
    imap: { ...defaults.imap, password: '' },
    smtp: { ...defaults.smtp, password: '' },
    appendSent: true,
  };
}
