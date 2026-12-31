import type { OauthProvider } from '../../../shared/types';
import { tr } from '../core/language';
import { YAHOO } from '../mailboxes/accountForm';

/** Calendar services with the address ready. */
export interface CalendarService {
  id: string;
  name: string;
  kind: 'caldav' | 'ics';
  url?: string;
  domains?: string[];
  note?: string;
  /** If the server has the sign-in on, you sign in on its site, without copying anything. */
  oauth?: OauthProvider;
}
export const SERVICES: CalendarService[] = [
  {
    id: 'icloud',
    name: 'iCloud',
    kind: 'caldav',
    url: 'https://caldav.icloud.com/',
    domains: ['icloud.com', 'me.com', 'mac.com'],
    note: tr`Serve una password specifica per le app, da creare su account.apple.com.`,
  },
  {
    id: 'google',
    name: 'Google',
    kind: 'ics',
    oauth: 'google',
    domains: ['gmail.com', 'googlemail.com'],
    note: tr`Sola lettura. In Google Calendar, dal computer: Impostazioni del calendario, «Integra calendario», copia l’«Indirizzo segreto in formato iCal».`,
  },
  {
    id: 'microsoft',
    name: tr`Outlook e Microsoft 365`,
    kind: 'ics',
    domains: ['outlook.com', 'outlook.it', 'hotmail.com', 'hotmail.it', 'live.com', 'live.it', 'msn.com'],
    note: tr`Sola lettura. In Outlook sul web: Impostazioni, Calendario, «Calendari condivisi», «Pubblica un calendario», copia il collegamento ICS. L’azienda può averlo disattivato.`,
  },
  {
    id: 'yahoo',
    name: 'Yahoo',
    kind: 'caldav',
    url: 'https://caldav.calendar.yahoo.com/',
    domains: YAHOO,
    note: tr`Serve una password per le app.`,
  },
  {
    id: 'infomaniak',
    name: 'Infomaniak',
    kind: 'caldav',
    url: 'https://sync.infomaniak.com/',
    domains: ['ik.me', 'ikmail.com', 'etik.com'],
    note: tr`Il nome utente e la password per le app sono nella pagina «Sincronizza» del calendario Infomaniak.`,
  },
  {
    id: 'nextcloud',
    name: 'Nextcloud',
    kind: 'caldav',
    note: tr`Scrivi l’indirizzo del tuo Nextcloud; serve una password per le app, da Impostazioni, Sicurezza.`,
  },
  {
    id: 'fastmail',
    name: 'Fastmail',
    kind: 'caldav',
    url: 'https://caldav.fastmail.com/dav/calendars',
    domains: ['fastmail.com', 'fastmail.fm'],
    note: tr`Serve una password per le app.`,
  },
  {
    id: 'gmx',
    name: 'GMX',
    kind: 'caldav',
    url: 'https://caldav.gmx.net/begenda/dav/users/',
    domains: ['gmx.de', 'gmx.net', 'gmx.at', 'gmx.ch'],
  },
  { id: 'webde', name: 'WEB.DE', kind: 'caldav', url: 'https://caldav.web.de/begenda/dav/users/', domains: ['web.de'] },
  {
    id: 'posteo',
    name: 'Posteo',
    kind: 'caldav',
    url: 'https://posteo.de:8443/',
    domains: ['posteo.de', 'posteo.net'],
  },
  { id: 'aruba', name: 'Aruba', kind: 'caldav', url: 'https://syncdav.aruba.it/' },
  { id: 'aol', name: 'AOL', kind: 'caldav', url: 'https://caldav.aol.com/', domains: ['aol.com'] },
  { id: 'caldav', name: tr`Altro CalDAV`, kind: 'caldav' },
  {
    id: 'ics',
    name: tr`Indirizzo iCal (.ics)`,
    kind: 'ics',
    note: tr`Sola lettura: festività, turni, calendari pubblicati.`,
  },
];
