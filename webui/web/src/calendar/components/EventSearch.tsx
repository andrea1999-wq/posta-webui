import { useQuery } from '@tanstack/react-query';
import type { CalendarEvent } from '../../../../shared/types';
import { eventKey, dayOf } from '../calendar';
import { api } from '../../core/api';
import { tr } from '../../core/language';
import { EventEntry } from './EventRow';

/** What was found, from last year to next. */
export function Found({
  q,
  color,
  onOpen,
}: {
  q: string;
  color: (e: CalendarEvent) => string | undefined;
  onOpen: (e: CalendarEvent) => void;
}) {
  const r = useQuery({
    queryKey: ['events', 'search', q],
    queryFn: () => api.searchEvents(q),
    enabled: q.length > 1,
    staleTime: 60_000,
    retry: false,
  });
  const today = dayOf(new Date());
  const l = r.data?.events ?? [];
  const after = l.filter((e) => e.end >= (e.allDay ? today : new Date().toISOString()));
  const before = l.filter((e) => !after.includes(e)).reverse();
  return (
    <div className="elenco">
      {r.error && (
        <div className="error-text" role="alert">
          {(r.error as Error).message}
        </div>
      )}
      {r.data?.errors.map((e) => (
        <div className="error-text" key={e.calendarId}>
          {e.name}: {e.error}
        </div>
      ))}
      {(
        [
          [tr`In arrivo`, after],
          [tr`Passati`, before],
        ] as const
      ).map(
        ([name, items]) =>
          items.length > 0 && (
            <section key={name}>
              <h2>{name}</h2>
              {items.map((e) => (
                <EventEntry key={eventKey(e)} e={e} day color={color(e)} onOpen={onOpen} />
              ))}
            </section>
          ),
      )}
      {r.isFetching && !l.length && <div className="spinner" />}
      {!l.length && !r.isFetching && !r.error && (
        <div className="muted">
          {q.length > 1
            ? tr`Nessun appuntamento con queste parole, da un anno fa a fra un anno.`
            : tr`Scrivi un titolo, un luogo o una persona.`}
        </div>
      )}
    </div>
  );
}
