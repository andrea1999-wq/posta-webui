import { CalendarDays, Mail, Server } from 'lucide-react';
import type { AccountView } from '../../../shared/types';
import { fornitoreDelServer, fornitoreDi } from '../accountForm';
import { LOGHI_MONO } from '../loghiMono';

/** I loghi stanno nell'app: per mostrarli non si chiede niente ai siti dei servizi. */
const FILE = import.meta.glob<string>('../loghi/*.{png,jpg}', { eager: true, query: '?url', import: 'default' });
const LOGHI = new Map(Object.entries(FILE).map(([via, url]) => [via.replace(/^.*\/|\.\w+$/g, ''), url]));
/** Servizi che usano il logo di un altro. */
const COME: Record<string, string> = { m365: 'microsoft', microsoft: 'outlook', alice: 'tim', ionosde: 'ionos', zohocom: 'zoho' };

/** Nei calendari «microsoft» è Outlook, e il file con quel nome è il marchio dell'azienda. */
export const logoDi = (id: string) => LOGHI.get(COME[id] ?? id) ?? null;

/** Il logo di un servizio; chi non ne ha uno (server a mano, CalDAV generico) ha un simbolo. */
export function Logo({ id, calendario }: { id: string; calendario?: boolean }) {
  const url = logoDi(id);
  return (
    <span className="logo-servizio" aria-hidden="true">
      {url ? <img src={url} alt="" /> : calendario ? <CalendarDays size={20} /> : <Server size={20} />}
    </span>
  );
}

export const monoDi = (id: string) => LOGHI_MONO[COME[id] ?? id] ?? null;

/** Il servizio di una casella: prima dall'indirizzo, poi dal server (i domini propri). */
export const servizioDi = (a: Pick<AccountView, 'email' | 'imap'>) => fornitoreDi(a.email ?? '') ?? fornitoreDelServer(a.imap?.host ?? '');

/** Il marchio a un colore di una casella; una busta se il servizio non è fra quelli conosciuti. */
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
