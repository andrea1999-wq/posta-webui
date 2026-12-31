import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';
import type { CalendarEvent } from '../../../../shared/types';
import { fromScreen } from '../../appearance/uiSize';
import { eventKey, dateOf, eventsOfDay, dayOf, dayName, timeOf, places, when } from '../calendar';
import { dayUnder } from '../drag';
import { lengthened, relocated } from '../moving';
import { tr } from '../../core/language';
import type { Grab } from '../useDragEvents';
import { tint } from './EventRow';
import type { ViewProps } from './MonthView';

/** Height of an hour, in pixels: the lines in calendar.css follow it. */
const HOUR_HEIGHT = 46;

export function Week({
  days,
  today,
  day,
  list,
  color,
  onDay,
  onCreate,
  onOpen,
  onGrab,
  onGrabDay,
}: ViewProps & { onGrab: Grab }) {
  const box = useRef<HTMLDivElement>(null);
  // Opens on working hours, not at midnight.
  useEffect(() => {
    if (box.current) box.current.scrollTop = 7 * HOUR_HEIGHT;
  }, []);
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const t = setInterval(() => setNow(new Date()), 60_000);
    return () => clearInterval(t);
  }, []);
  /** Near the edges the hours scroll by themselves; it counts how much, or the event would stay behind. */
  const scrolls = (y: number) => {
    const b = box.current;
    if (!b) return 0;
    const r = b.getBoundingClientRect();
    if (y > r.bottom - 36) b.scrollTop += 14;
    else if (y < r.top + 70) b.scrollTop -= 14;
    return b.scrollTop;
  };
  const inMinutes = (dy: number, scrolled: number) =>
    Math.round((((fromScreen(dy) + scrolled) / HOUR_HEIGHT) * 60) / 15) * 15;
  const moveTo = (p: ReactPointerEvent, e: CalendarEvent, from: string) => {
    const before = box.current?.scrollTop ?? 0;
    onGrab(p, e, (_dx, dy, x, y) => {
      const scrolled = scrolls(y) - before;
      const a = dayUnder(x, y) ?? from;
      return relocated(
        e,
        Math.round((dateOf(a).getTime() - dateOf(from).getTime()) / 86_400_000),
        inMinutes(dy, scrolled),
      );
    });
  };
  const lengthen = (p: ReactPointerEvent, e: CalendarEvent) => {
    p.stopPropagation();
    const before = box.current?.scrollTop ?? 0;
    onGrab(p, e, (_dx, dy, _x, y) => lengthened(e, inMinutes(dy, scrolls(y) - before)));
  };
  return (
    <div className="settimana" ref={box}>
      <div className="sett-testa">
        <span />
        {days.map((g) => (
          <div key={g} data-giorno={g} className={g === day ? 'scelta' : ''}>
            <button
              className={`sett-giorno ${g === today ? 'oggi' : ''}`}
              aria-pressed={g === day}
              onClick={() => onDay(g)}
            >
              {dayName(g, { weekday: 'short', day: 'numeric' })}
            </button>
            {eventsOfDay(list, g)
              .filter((e) => e.allDay)
              .map((e) => (
                <button
                  key={eventKey(e)}
                  onPointerDown={(p) => onGrabDay(p, e, g)}
                  className="pillola piena"
                  style={tint(color(e))}
                  title={e.title}
                  onClick={() => onOpen(e)}
                >
                  {e.title || tr`(senza titolo)`}
                </button>
              ))}
          </div>
        ))}
      </div>
      <div className="sett-ore" style={{ height: 24 * HOUR_HEIGHT }}>
        <div className="ore">
          {Array.from({ length: 23 }, (_, i) => (
            <span key={i} style={{ top: (i + 1) * HOUR_HEIGHT }}>
              {i + 1}:00
            </span>
          ))}
        </div>
        {days.map((g) => (
          <div
            key={g}
            data-giorno={g}
            className="colonna"
            onDoubleClick={(e) =>
              e.target === e.currentTarget &&
              onCreate(g, Math.floor(fromScreen(e.clientY - e.currentTarget.getBoundingClientRect().top) / HOUR_HEIGHT))
            }
          >
            {places(list, g).map((p) => (
              <button
                key={eventKey(p.event)}
                onPointerDown={(x) => moveTo(x, p.event, g)}
                className={`blocco ${p.event.tentative ? 'forse' : ''}`}
                style={{
                  ...tint(color(p.event)),
                  top: (p.from / 60) * HOUR_HEIGHT,
                  height: ((p.to - p.from) / 60) * HOUR_HEIGHT - 2,
                  left: `${(p.column / p.columns) * 100}%`,
                  width: `calc(${100 / p.columns}% - 3px)`,
                }}
                title={`${when(p.event)} ${p.event.title}`}
                onClick={() => onOpen(p.event)}
              >
                <b>{p.event.title || tr`(senza titolo)`}</b> {timeOf(p.event.start)}
                {p.event.editable && dayOf(new Date(new Date(p.event.end).getTime() - 1)) === g && (
                  <span className="maniglia" onPointerDown={(x) => lengthen(x, p.event)} />
                )}
              </button>
            ))}
            {g === today && (
              <div className="adesso" style={{ top: ((now.getHours() * 60 + now.getMinutes()) / 60) * HOUR_HEIGHT }} />
            )}
          </div>
        ))}
      </div>
    </div>
  );
}
