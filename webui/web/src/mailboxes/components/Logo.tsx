import { CalendarDays, Mail, Server } from 'lucide-react';
import type { AccountView } from '../../../../shared/types';
import { fornitoreDelServer, fornitoreDi } from '../accountForm';
import { LOGHI_MONO } from '../monoLogos';

/** The logos are in the app: showing them asks nothing of the services' sites. */
const FILE = import.meta.glob<string>('../logos/*.{png,jpg}', { eager: true, query: '?url', import: 'default' });
const LOGHI = new Map(Object.entries(FILE).map(([via, url]) => [via.replace(/^.*\/|\.\w+$/g, ''), url]));
/** Services using another's logo. */
const COME: Record<string, string> = { m365: 'microsoft', microsoft: 'outlook', alice: 'tim', ionosde: 'ionos', zohocom: 'zoho' };

/** In calendars "microsoft" is Outlook, and the file with that name is the company's brand. */
export const logoDi = (id: string) => LOGHI.get(COME[id] ?? id) ?? null;

/** A service's logo; those without one (manual server, generic CalDAV) get a symbol. */
export function Logo({ id, calendario }: { id: string; calendario?: boolean }) {
  const url = logoDi(id);
  return (
    <span className="logo-servizio" aria-hidden="true">
      {url ? <img src={url} alt="" /> : calendario ? <CalendarDays size={20} /> : <Server size={20} />}
    </span>
  );
}

export const monoDi = (id: string) => LOGHI_MONO[COME[id] ?? id] ?? null;

/** A mailbox's service: first from the address, then from the server (own domains). */
export const servizioDi = (a: Pick<AccountView, 'email' | 'imap'>) => fornitoreDi(a.email ?? '') ?? fornitoreDelServer(a.imap?.host ?? '');

/** A mailbox's single-colour brand; an envelope if the service isn't a known one. */
export function LogoMono({ account }: { account: Pick<AccountView, 'email' | 'imap'> }) {
  const s = servizioDi(account);
  const logo = s && monoDi(s.id);
  return logo ? (
    <svg className="logo-mono" viewBox={logo[0]} width={18} height={18} aria-hidden="true">
      <path fill="currentColor" fillRule="evenodd" d={logo[1]} />
    </svg>
  ) : (
    <Mail className="logo-mono" size={18} aria-hidden="true" />
  );
}
