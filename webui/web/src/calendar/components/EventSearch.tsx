import { useQuery } from '@tanstack/react-query';
import type { CalendarEvent } from '../../../../shared/types';
import { chiaveEvento, giornoDi } from '../calendar';
import { api } from '../../core/api';
import { tr } from '../../core/language';
import { Voce } from './EventRow';

/** What was found, from last year to next. */
export function Trovati({ q, colore, onApri }: { q: string; colore: (e: CalendarEvent) => string | undefined; onApri: (e: CalendarEvent) => void }) {
  const r = useQuery({ queryKey: ['events', 'search', q], queryFn: () => api.searchEvents(q), enabled: q.length > 1, staleTime: 60_000, retry: false });
  const oggi = giornoDi(new Date());
  const l = r.data?.events ?? [];
  const dopo = l.filter((e) => e.end >= (e.allDay ? oggi : new Date().toISOString()));
  const prima = l.filter((e) => !dopo.includes(e)).reverse();
  return (
    <div className="elenco">
      {r.error && <div className="error-text" role="alert">{(r.error as Error).message}</div>}
      {r.data?.errors.map((e) => <div className="error-text" key={e.calendarId}>{e.name}: {e.error}</div>)}
      {([[tr`In arrivo`, dopo], [tr`Passati`, prima]] as const).map(([nome, voci]) => voci.length > 0 && (
        <section key={nome}>
          <h2>{nome}</h2>
          {voci.map((e) => <Voce key={chiaveEvento(e)} e={e} giorno colore={colore(e)} onApri={onApri} />)}
        </section>
      ))}
      {r.isFetching && !l.length && <div className="spinner" />}
      {!l.length && !r.isFetching && !r.error && <div className="muted">{q.length > 1 ? tr`Nessun appuntamento con queste parole, da un anno fa a fra un anno.` : tr`Scrivi un titolo, un luogo o una persona.`}</div>}
    </div>
  );
}
