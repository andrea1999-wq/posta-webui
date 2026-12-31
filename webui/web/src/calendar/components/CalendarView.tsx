import { useQueryClient } from '@tanstack/react-query';
import {
  Bell,
  CalendarPlus,
  ChevronLeft,
  ChevronRight,
  FileUp,
  Lock,
  Menu,
  Plus,
  Search,
  Settings2,
  X,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import type { CalendarEvent, CalendarSource, CalendarView as CalendarInfo } from '../../../../shared/types';
import { api } from '../../core/api';
import { useCalendars, useEvents, useMe } from '../../core/hooks';
import { tr } from '../../core/language';
import {
  usualCalendar,
  eventKey,
  eventsOfDay,
  LIST_DAYS,
  viewDays,
  dayOf,
  dayName,
  period,
  addDays,
  addMonths,
  writable as writableCalendars,
  previousView,
  type View,
} from '../calendar';
import { formOf, newForm, type EventForm } from '../eventForm';
import { openFile } from '../openedFile';
import { useDragEvents } from '../useDragEvents';
import { EventDialog } from './EventDialog';
import { tint, EventEntry } from './EventRow';
import { Found } from './EventSearch';
import { Month, type ViewProps } from './MonthView';
import { Week } from './WeekView';

const VIEWS: [View, string][] = [
  ['mese', tr`Mese`],
  ['settimana', tr`Settimana`],
  ['elenco', tr`Elenco`],
];
const capitalize = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/** Today, updated by itself when midnight passes. */
function useToday() {
  const [today, setToday] = useState(() => dayOf(new Date()));
  useEffect(() => {
    const t = setInterval(() => setToday(dayOf(new Date())), 30_000);
    return () => clearInterval(t);
  }, []);
  return today;
}

interface Props {
  /** Where to open: it changes when a notice is tapped. */
  day?: string;
  onManage: () => void;
  /** Opens the settings of the calendar: notices, reminders, invitations. */
  onSettings: () => void;
  onToast: (text: string, error?: boolean) => void;
  onMenu: () => void;
}

export function CalendarView({ day, onManage, onSettings, onToast, onMenu }: Props) {
  const qc = useQueryClient();
  const today = useToday();
  const sources = useCalendars(true);
  const calendars = useMemo(
    () => new Map((sources.data ?? []).flatMap((f) => f.calendars.map((c) => [c.id, c] as const))),
    [sources.data],
  );
  const [view, setView] = useState<View>(previousView);
  useEffect(() => localStorage.setItem('vistaCalendario', view), [view]);
  const [currentDay, setDay] = useState(day ?? today);
  useEffect(() => {
    if (day) setDay(day);
  }, [day]);
  /** `null`: not searching. */
  const [search, setSearch] = useState<string | null>(null);
  const [words, setWords] = useState('');
  useEffect(() => {
    const t = window.setTimeout(() => setWords((search ?? '').trim()), 300);
    return () => window.clearTimeout(t);
  }, [search]);
  const picker = useRef<HTMLInputElement>(null);
  const [openDialog, setOpenDialog] = useState<{ event: CalendarEvent } | { created: EventForm } | null>(null);

  const days = useMemo(() => viewDays(view, currentDay), [view, currentDay]);
  const [start, end] = period(days);
  const events = useEvents(start, end, calendars.size > 0);
  const { list, grab, grabDay } = useDragEvents(calendars.size ? (events.data?.events ?? []) : [], onToast);
  const writable = writableCalendars(sources.data);
  const usualAlerts = useMe().data?.preferences.calendarAlerts;
  const color = (e: CalendarEvent) => calendars.get(e.calendarId)?.color;

  const moveTo = (n: number) =>
    setDay((g) => (view === 'mese' ? addMonths(g, n) : addDays(g, n * (view === 'settimana' ? 7 : LIST_DAYS))));
  const created = (g: string, atHour?: number) => {
    if (!writable.length)
      return onToast(
        calendars.size ? tr`I calendari collegati si possono solo leggere.` : tr`Prima collega un calendario.`,
        true,
      );
    setOpenDialog({ created: newForm(g, usualCalendar(writable)!.id, new Date(), atHour, usualAlerts) });
  };
  const enable = async (c: CalendarInfo) => {
    try {
      qc.setQueryData<CalendarSource[]>(['calendars'], await api.updateCalendar({ ...c, visible: !c.visible }));
      await qc.invalidateQueries({ queryKey: ['events'] });
    } catch (err) {
      onToast((err as Error).message, true);
    }
  };

  const title =
    view === 'mese'
      ? dayName(currentDay, { month: 'long', year: 'numeric' })
      : view === 'settimana'
        ? `${dayName(days[0]!, { day: 'numeric', month: 'short' })} – ${dayName(days[6]!, { day: 'numeric', month: 'short', year: 'numeric' })}`
        : tr`Dal ${dayName(currentDay, { day: 'numeric', month: 'long' })}`;
  const ofDay = eventsOfDay(list, currentDay);
  const common: ViewProps = {
    days,
    day: currentDay,
    today,
    list,
    color,
    onDay: setDay,
    onCreate: created,
    onOpen: (event) => setOpenDialog({ event }),
    onGrabDay: grabDay,
  };

  return (
    <main className="pane calendario">
      <div className="cal-testa">
        <button
          className="icon-btn mobile-only"
          title={tr`Account e cartelle`}
          aria-label={tr`Account e cartelle`}
          onClick={onMenu}
        >
          <Menu size={25} />
        </button>
        {search === null ? (
          <h1>{capitalize(title)}</h1>
        ) : (
          <div className="cal-cerca">
            <Search size={17} />
            <input
              className="input"
              type="search"
              autoFocus
              maxLength={200}
              placeholder={tr`Cerca fra gli appuntamenti`}
              aria-label={tr`Cerca fra gli appuntamenti`}
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              onKeyDown={(e) => e.key === 'Escape' && setSearch(null)}
            />
          </div>
        )}
        {calendars.size > 0 && (
          <button
            className="icon-btn"
            title={search === null ? tr`Cerca` : tr`Chiudi la ricerca`}
            aria-label={search === null ? tr`Cerca` : tr`Chiudi la ricerca`}
            onClick={() => setSearch(search === null ? '' : null)}
          >
            {search === null ? <Search size={18} /> : <X size={18} />}
          </button>
        )}
        {events.isFetching && <div className="spinner" />}
        <button
          className="btn"
          onClick={() => {
            setDay(today);
            setSearch(null);
          }}
        >{tr`Oggi`}</button>
        <button className="icon-btn" title={tr`Indietro`} onClick={() => moveTo(-1)}>
          <ChevronLeft size={19} />
        </button>
        <button className="icon-btn" title={tr`Avanti`} onClick={() => moveTo(1)}>
          <ChevronRight size={19} />
        </button>
        <div className="segmented cal-viste">
          {VIEWS.map(([v, name]) => (
            <button
              key={v}
              className={view === v ? 'on' : ''}
              aria-pressed={view === v}
              onClick={() => {
                setView(v);
                setSearch(null);
              }}
            >
              {name}
            </button>
          ))}
        </div>
        <button className="btn primary desktop-only" onClick={() => created(currentDay)}>
          <Plus size={15} /> {tr`Evento`}
        </button>
      </div>
      {(sources.error || events.error) && (
        <div className="banner error">{((sources.error ?? events.error) as Error).message}</div>
      )}
      {events.data?.errors.map((e) => (
        <div className="banner error" key={e.calendarId}>
          {e.name}: {e.error}
        </div>
      ))}
      {sources.isSuccess && calendars.size === 0 ? (
        <div className="empty-reader">
          <div>
            <CalendarPlus size={40} />
            <p>{tr`Ancora nessun calendario.`}</p>
            <button className="btn primary" onClick={onManage}>{tr`Collega un calendario`}</button>
          </div>
        </div>
      ) : search !== null ? (
        <div className="cal-corpo solo-elenco">
          <Found q={words} color={color} onOpen={(event) => setOpenDialog({ event })} />
        </div>
      ) : (
        <div className={`cal-corpo ${view === 'elenco' ? 'solo-elenco' : ''}`}>
          {view === 'mese' && <Month {...common} />}
          {view === 'settimana' && <Week {...common} onGrab={grab} />}
          {view === 'elenco' && (
            <div className="elenco">
              {days.map((g) => {
                const l = eventsOfDay(list, g);
                return l.length ? (
                  <section key={g}>
                    <h2 className={g === today ? 'oggi' : ''}>
                      {g === today ? tr`Oggi, ${dayName(g)}` : capitalize(dayName(g))}
                    </h2>
                    {l.map((e) => (
                      <EventEntry
                        key={eventKey(e)}
                        e={e}
                        color={color(e)}
                        onOpen={(event) => setOpenDialog({ event })}
                      />
                    ))}
                  </section>
                ) : null;
              })}
              {!list.length && !events.isFetching && (
                <div className="muted">{tr`Niente in programma nelle prossime sei settimane.`}</div>
              )}
            </div>
          )}
          <aside className="cal-lato">
            {view !== 'elenco' && (
              <section>
                <h2>{currentDay === today ? tr`Oggi, ${dayName(currentDay)}` : capitalize(dayName(currentDay))}</h2>
                {ofDay.map((e) => (
                  <EventEntry key={eventKey(e)} e={e} color={color(e)} onOpen={(event) => setOpenDialog({ event })} />
                ))}
                {!ofDay.length && <div className="muted">{tr`Niente in programma.`}</div>}
              </section>
            )}
            <section>
              <h2>
                {tr`Calendari`}
                <span className="cal-gestisci">
                  <button
                    className="icon-btn"
                    title={tr`Apri un file .ics`}
                    aria-label={tr`Apri un file .ics`}
                    onClick={() => picker.current?.click()}
                  >
                    <FileUp size={16} />
                  </button>
                  <button
                    className="icon-btn"
                    title={tr`Notifiche del calendario`}
                    aria-label={tr`Notifiche del calendario`}
                    onClick={onSettings}
                  >
                    <Bell size={16} />
                  </button>
                  <button
                    className="icon-btn"
                    title={tr`Gestisci i calendari`}
                    aria-label={tr`Gestisci i calendari`}
                    onClick={onManage}
                  >
                    <Settings2 size={16} />
                  </button>
                </span>
              </h2>
              {[...calendars.values()].map((c) => (
                <label className="check cal-scelta" key={c.id} style={tint(c.color)}>
                  <input type="checkbox" checked={c.visible} onChange={() => void enable(c)} /> <span>{c.name}</span>
                  {!c.writable && <Lock size={12} aria-label={tr`Sola lettura`} />}
                </label>
              ))}
            </section>
          </aside>
        </div>
      )}
      <input
        ref={picker}
        type="file"
        accept=".ics,text/calendar"
        hidden
        onChange={(e) => {
          const file = e.target.files?.[0];
          // The same file can be chosen again.
          e.target.value = '';
          if (file) openFile(file);
        }}
      />
      {calendars.size > 0 && (
        <button className="fab mobile-only" title={tr`Nuovo evento`} onClick={() => created(currentDay)}>
          <Plus size={24} />
        </button>
      )}
      {openDialog && (
        <EventDialog
          key={'event' in openDialog ? openDialog.event.href + openDialog.event.start : 'nuovo'}
          event={'event' in openDialog ? openDialog.event : null}
          initial={'event' in openDialog ? formOf(openDialog.event) : openDialog.created}
          calendars={
            'event' in openDialog
              ? [...calendars.values()].filter((c) => c.id === openDialog.event.calendarId)
              : writable
          }
          onClose={() => setOpenDialog(null)}
          onDone={(text, g) => {
            setOpenDialog(null);
            if (g) setDay(g);
            onToast(text);
            void qc.invalidateQueries({ queryKey: ['events'] });
          }}
        />
      )}
    </main>
  );
}
