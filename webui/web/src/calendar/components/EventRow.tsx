import { Lock, MapPin, Repeat, Video } from 'lucide-react';
import type { CSSProperties } from 'react';
import type { CalendarEvent } from '../../../../shared/types';
import { dayOf, dayName, when } from '../calendar';
import { tr } from '../../core/language';

export const tint = (c: string | undefined) => ({ '--cal': c ?? 'var(--muted)' }) as CSSProperties;

/** An event in a list. */
export function EventEntry({
  e,
  color,
  onOpen,
  day,
}: {
  e: CalendarEvent;
  color: string | undefined;
  onOpen: (e: CalendarEvent) => void;
  /** Says the day too: outside a day's list. */ day?: boolean;
}) {
  return (
    <div className="voce-riga">
      <button className={`voce ${e.tentative ? 'forse' : ''}`} style={tint(color)} onClick={() => onOpen(e)}>
        <span className="voce-ora">
          {day &&
            `${dayName(e.allDay ? e.start.slice(0, 10) : dayOf(new Date(e.start)), { weekday: 'short', day: 'numeric', month: 'long', year: 'numeric' })} · `}
          {when(e)}
        </span>
        <span className="voce-titolo">
          {e.title || tr`(senza titolo)`} {e.recurring && <Repeat size={12} aria-label={tr`Si ripete`} />}{' '}
          {!e.editable && <Lock size={12} aria-label={tr`Sola lettura`} />}
        </span>
        {e.location && e.location !== e.join && (
          <span className="voce-dove">
            <MapPin size={12} /> {e.location}
          </span>
        )}
      </button>
      {e.join && (
        <a
          className="icon-btn"
          href={e.join}
          target="_blank"
          rel="noopener noreferrer"
          title={tr`Partecipa`}
          aria-label={tr`Partecipa`}
        >
          <Video size={18} />
        </a>
      )}
    </div>
  );
}
