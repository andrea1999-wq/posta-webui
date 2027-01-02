import { CalendarDays, Mail, Server } from 'lucide-react';
import type { AccountView } from '../../../../shared/types';
import { providerOfServer, providerOf } from '../accountForm';
import { MONO_LOGOS } from '../monoLogos';

/** The logos are in the app: showing them asks nothing of the services' sites. */
const FILE = import.meta.glob<string>('../logos/*.{png,jpg}', { eager: true, query: '?url', import: 'default' });
const LOGOS = new Map(Object.entries(FILE).map(([file, url]) => [file.replace(/^.*\/|\.\w+$/g, ''), url]));
/** Services using another's logo. */
const HOW: Record<string, string> = {
  m365: 'microsoft',
  microsoft: 'outlook',
  alice: 'tim',
  ionosde: 'ionos',
  postecertifica: 'postecert',
  zohocom: 'zoho',
};

/** In calendars "microsoft" is Outlook, and the file with that name is the company's brand. */
export const logoOf = (id: string) => LOGOS.get(HOW[id] ?? id) ?? null;

/** A service's logo; those without one (manual server, generic CalDAV) get a symbol. */
export function Logo({ id, calendar }: { id: string; calendar?: boolean }) {
  const url = logoOf(id);
  return (
    <span className="logo-servizio" aria-hidden="true">
      {url ? <img src={url} alt="" /> : calendar ? <CalendarDays size={20} /> : <Server size={20} />}
    </span>
  );
}

export const monoOf = (id: string) => MONO_LOGOS[HOW[id] ?? id] ?? null;

/** A mailbox's service: first from the address, then from the server (own domains). */
export const serviceOf = (a: Pick<AccountView, 'email' | 'imap'>) =>
  providerOf(a.email ?? '') ?? providerOfServer(a.imap?.host ?? '');

/** A mailbox's single-colour brand; an envelope if the service isn't a known one. */
export function LogoMono({ account }: { account: Pick<AccountView, 'email' | 'imap'> }) {
  const s = serviceOf(account);
  const logo = s && monoOf(s.id);
  return logo ? (
    <svg className="logo-mono" viewBox={logo[0]} width={18} height={18} aria-hidden="true">
      <path fill="currentColor" fillRule="evenodd" d={logo[1]} />
    </svg>
  ) : (
    <Mail className="logo-mono" size={18} aria-hidden="true" />
  );
}
