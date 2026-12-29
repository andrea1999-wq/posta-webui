import type { OauthProvider } from '../../../shared/types';
import { tr } from '../core/language';
import { YAHOO } from '../mailboxes/accountForm';

/** Calendar services with the address ready. */
export interface ServizioCalendario {
  id: string;
  nome: string;
  kind: 'caldav' | 'ics';
  url?: string;
  domini?: string[];
  nota?: string;
  /** If the server has the sign-in on, you sign in on its site, without copying anything. */
  oauth?: OauthProvider;
}
export const SERVIZI: ServizioCalendario[] = [
  { id: 'icloud', nome: 'iCloud', kind: 'caldav', url: 'https://caldav.icloud.com/', domini: ['icloud.com', 'me.com', 'mac.com'], nota: tr`Serve una password specifica per le app, da creare su account.apple.com.` },
  { id: 'google', nome: 'Google', kind: 'ics', oauth: 'google', domini: ['gmail.com', 'googlemail.com'], nota: tr`Sola lettura. In Google Calendar, dal computer: Impostazioni del calendario, «Integra calendario», copia l’«Indirizzo segreto in formato iCal».` },
  { id: 'microsoft', nome: tr`Outlook e Microsoft 365`, kind: 'ics', domini: ['outlook.com', 'outlook.it', 'hotmail.com', 'hotmail.it', 'live.com', 'live.it', 'msn.com'], nota: tr`Sola lettura. In Outlook sul web: Impostazioni, Calendario, «Calendari condivisi», «Pubblica un calendario», copia il collegamento ICS. L’azienda può averlo disattivato.` },
  { id: 'yahoo', nome: 'Yahoo', kind: 'caldav', url: 'https://caldav.calendar.yahoo.com/', domini: YAHOO, nota: tr`Serve una password per le app.` },
  { id: 'infomaniak', nome: 'Infomaniak', kind: 'caldav', url: 'https://sync.infomaniak.com/', domini: ['ik.me', 'ikmail.com', 'etik.com'], nota: tr`Il nome utente e la password per le app sono nella pagina «Sincronizza» del calendario Infomaniak.` },
  { id: 'nextcloud', nome: 'Nextcloud', kind: 'caldav', nota: tr`Scrivi l’indirizzo del tuo Nextcloud; serve una password per le app, da Impostazioni, Sicurezza.` },
  { id: 'fastmail', nome: 'Fastmail', kind: 'caldav', url: 'https://caldav.fastmail.com/dav/calendars', domini: ['fastmail.com', 'fastmail.fm'], nota: tr`Serve una password per le app.` },
  { id: 'gmx', nome: 'GMX', kind: 'caldav', url: 'https://caldav.gmx.net/begenda/dav/users/', domini: ['gmx.de', 'gmx.net', 'gmx.at', 'gmx.ch'] },
  { id: 'webde', nome: 'WEB.DE', kind: 'caldav', url: 'https://caldav.web.de/begenda/dav/users/', domini: ['web.de'] },
  { id: 'posteo', nome: 'Posteo', kind: 'caldav', url: 'https://posteo.de:8443/', domini: ['posteo.de', 'posteo.net'] },
  { id: 'aruba', nome: 'Aruba', kind: 'caldav', url: 'https://syncdav.aruba.it/' },
  { id: 'aol', nome: 'AOL', kind: 'caldav', url: 'https://caldav.aol.com/', domini: ['aol.com'] },
  { id: 'caldav', nome: tr`Altro CalDAV`, kind: 'caldav' },
  { id: 'ics', nome: tr`Indirizzo iCal (.ics)`, kind: 'ics', nota: tr`Sola lettura: festività, turni, calendari pubblicati.` },
];
