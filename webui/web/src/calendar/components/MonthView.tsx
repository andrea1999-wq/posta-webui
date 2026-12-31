import type { PointerEvent as ReactPointerEvent } from 'react';
import type { CalendarEvent } from '../../../../shared/types';
import { eventKey, eventsOfDay, dayName, timeOf, when } from '../calendar';
import { tr } from '../../core/language';
import { tint } from './EventRow';

export interface ViewProps {
  days: string[];
  /** The chosen day. */
  day: string;
  today: string;
  list: CalendarEvent[];
  color: (e: CalendarEvent) => string | undefined;
  onDay: (g: string) => void;
  onCreate: (g: string, atHour?: number) => void;
  onOpen: (e: CalendarEvent) => void;
  onGrabDay: (p: ReactPointerEvent, e: CalendarEvent, from: string) => void;
}

export function Month({ days, day, today, list, color, onDay, onCreate, onOpen, onGrabDay }: ViewProps) {
  return (
    <div className="mese" style={{ gridTemplateRows: `auto repeat(${days.length / 7}, minmax(0, 1fr))` }}>
      {days.slice(0, 7).map((g) => (
        <div key={g} className="mese-nome">
          {dayName(g, { weekday: 'short' })}
        </div>
      ))}
      {days.map((g) => {
        const l = eventsOfDay(list, g);
        const shown = l.length > 4 ? l.slice(0, 3) : l;
        return (
          <div
            key={g}
            data-giorno={g}
            className={`casella ${g.slice(0, 7) === day.slice(0, 7) ? '' : 'fuori'} ${g === day ? 'scelta' : ''}`}
            onClick={() => onDay(g)}
            onDoubleClick={() => onCreate(g)}
          >
            <button
              className={`numero ${g === today ? 'oggi' : ''}`}
              aria-label={`${dayName(g)}, ${l.length === 1 ? tr`1 evento` : tr`${l.length} eventi`}`}
              aria-pressed={g === day}
            >
              {Number(g.slice(8))}
            </button>
            <div className="casella-eventi">
              {shown.map((e) => (
                <button
                  key={eventKey(e)}
                  className={`pillola ${e.allDay ? 'piena' : ''} ${e.tentative ? 'forse' : ''}`}
                  style={tint(color(e))}
                  title={`${when(e)} ${e.title}`}
                  onPointerDown={(p) => onGrabDay(p, e, g)}
                  onClick={(x) => {
                    x.stopPropagation();
                    onOpen(e);
                  }}
                  onDoubleClick={(x) => x.stopPropagation()}
                >
                  {!e.allDay && <span>{timeOf(e.start)}</span>} {e.title || tr`(senza titolo)`}
                </button>
              ))}
              {l.length > shown.length && <span className="altri">{tr`altri ${l.length - shown.length}`}</span>}
            </div>
            <div className="puntini" aria-hidden>
              {l.slice(0, 4).map((e, i) => (
                <i key={i} style={tint(color(e))} />
              ))}
            </div>
          </div>
        );
      })}
    </div>
  );
}
