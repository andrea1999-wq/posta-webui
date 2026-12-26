import { CalendarDays, Server } from 'lucide-react';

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
