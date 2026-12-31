import { X } from 'lucide-react';
import { useEffect, useState } from 'react';
import type { CalendarEvent, CalendarView as CalendarInfo, EventRepeat } from '../../../../shared/types';
import { api } from '../../core/api';
import { confirm } from '../../core/dialogs';
import { useAccounts, useCalendars, useMe } from '../../core/hooks';
import { tr } from '../../core/language';
import { AddressInput } from '../../writing/components/Recipients';
import { targetEvent, ZONE, dayName, when, rememberCalendar } from '../calendar';
import { withStart, fromForm, type EventForm } from '../eventForm';
import { USUAL_ALERTS } from '../reminders';
import { Hyperlinks } from './EventLinks';
import { Guests } from './GuestList';
import { PlaceField } from './PlaceField';
import { Reminders } from './RemindersField';

const REPEAT: [EventRepeat, string][] = [
  ['daily', tr`Ogni giorno`],
  ['weekly', tr`Ogni settimana`],
  ['monthly', tr`Ogni mese`],
  ['yearly', tr`Ogni anno`],
];

/** An event's form, to create or change it. */
export function EventDialog({
  event,
  initial,
  calendars,
  onClose,
  onDone,
}: {
  event: CalendarEvent | null;
  initial: EventForm;
  calendars: CalendarInfo[];
  onClose: () => void;
  onDone: (text: string, day?: string) => void;
}) {
  const [m, setM] = useState(initial);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [asks, setAsks] = useState(false);
  const usualAlerts = useMe().data?.preferences.calendarAlerts ?? USUAL_ALERTS;
  const mailboxes = useAccounts(true).data ?? [];
  const source = useCalendars(true).data?.find((f) => f.calendars.some((c) => c.id === m.calendarId));
  const google = source?.kind === 'google';
  // Whoever was invited by others can't invite in their place.
  const organize =
    !event?.organizer ||
    [...mailboxes.map((a) => a.email), ...(google ? [source.user] : [])].some(
      (a) => a.toLowerCase() === event.organizer!.toLowerCase(),
    );
  const invite = organize && !event?.recurrenceId && (google || mailboxes.length > 0);
  const change = (p: Partial<EventForm>) => setM((x) => ({ ...x, ...p }));
  const reads = !!event && !event.editable;
  const ofSeries = !!event?.recurring && !event.recurrenceId;
  const perform = async (f: () => Promise<void>) => {
    setBusy(true);
    setError('');
    try {
      await f();
    } catch (err) {
      setError((err as Error).message);
      setBusy(false);
    }
  };
  const save = () => {
    const r = fromForm(m, event ? initial : undefined);
    if ('error' in r) return setError(r.error);
    void perform(async () => {
      if (event) await api.updateEvent(targetEvent(event), r.event);
      else {
        await api.createEvent(m.calendarId, r.event);
        rememberCalendar(m.calendarId);
      }
      onDone(event ? tr`Evento aggiornato` : tr`Evento creato`, m.fromDay);
    });
  };
  const erase = (single: boolean) =>
    void perform(async () => {
      await api.deleteEvent(targetEvent(event!), single, ZONE);
      onDone(tr`Evento eliminato`);
    });
  const close = async () => {
    if (
      JSON.stringify(m) === JSON.stringify(initial) ||
      (await confirm(tr`Buttare le modifiche?`, tr`Butta via`, { danger: true }))
    )
      onClose();
  };
  useEffect(() => {
    const k = (e: KeyboardEvent) => e.key === 'Escape' && close();
    window.addEventListener('keydown', k);
    return () => window.removeEventListener('keydown', k);
  });

  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && close()}>
      <form
        className="dialog evento"
        role="dialog"
        aria-modal="true"
        onSubmit={(e) => {
          e.preventDefault();
          if (!reads) save();
        }}
      >
        <div className="dialog-head">
          <h2>{reads ? event.title || tr`(senza titolo)` : event ? tr`Modifica evento` : tr`Nuovo evento`}</h2>
          <button type="button" className="icon-btn" onClick={close} title={tr`Chiudi`}>
            <X size={17} />
          </button>
        </div>
        <div className="dialog-body">
          {reads ? (
            <>
              <div>
                {dayName(m.fromDay, { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' })}
                <br />
                {when(event)}
              </div>
              <Hyperlinks join={event.join} location={event.location} />
              {event.location && (
                <div>
                  <span className="label">{tr`Luogo`}</span>
                  {event.location}
                </div>
              )}
              {event.description && (
                <div>
                  <span className="label">{tr`Note`}</span>
                  <div className="evento-note">{event.description}</div>
                </div>
              )}
              <div className="hint">{tr`${calendars[0]?.name}: questo calendario si può solo leggere.`}</div>
            </>
          ) : (
            <>
              {ofSeries && (
                <div className="banner">{tr`Fa parte di una serie: le modifiche valgono per tutte le volte.`}</div>
              )}
              {event?.recurrenceId && (
                <div className="banner">{tr`È una volta cambiata a mano: le modifiche valgono solo per questa.`}</div>
              )}
              {event && <Hyperlinks join={event.join} location="" />}
              {event && organize && !!event.guests.length && (
                <div className="banner">{tr`Se cambi giorno, ora o luogo, gli invitati ricevono un avviso.`}</div>
              )}
              <input
                className="input grande"
                aria-label={tr`Titolo`}
                placeholder={tr`Titolo`}
                autoFocus={!event}
                maxLength={500}
                value={m.title}
                onChange={(e) => change({ title: e.target.value })}
              />
              <label className="check">
                <input
                  type="checkbox"
                  checked={m.allDay}
                  onChange={(e) =>
                    change({
                      allDay: e.target.checked,
                      reminders: e.target.checked ? usualAlerts.allDay : usualAlerts.timed,
                    })
                  }
                />{' '}
                {tr`Tutto il giorno`}
              </label>
              <div className="grid2">
                <div>
                  <label className="label">{tr`Inizio`}</label>
                  <div className="data-ora">
                    <input
                      className="input"
                      type="date"
                      aria-label={tr`Giorno di inizio`}
                      required
                      value={m.fromDay}
                      onChange={(e) => setM(withStart(m, e.target.value, m.fromHour))}
                    />
                    {!m.allDay && (
                      <input
                        className="input"
                        type="time"
                        aria-label={tr`Ora di inizio`}
                        required
                        value={m.fromHour}
                        onChange={(e) => setM(withStart(m, m.fromDay, e.target.value))}
                      />
                    )}
                  </div>
                </div>
                <div>
                  <label className="label">{tr`Fine`}</label>
                  <div className="data-ora">
                    <input
                      className="input"
                      type="date"
                      aria-label={tr`Giorno di fine`}
                      required
                      value={m.toDay}
                      onChange={(e) => change({ toDay: e.target.value })}
                    />
                    {!m.allDay && (
                      <input
                        className="input"
                        type="time"
                        aria-label={tr`Ora di fine`}
                        required
                        value={m.toHour}
                        onChange={(e) => change({ toHour: e.target.value })}
                      />
                    )}
                  </div>
                </div>
              </div>
              {!event?.recurrenceId && (
                <div className="grid2">
                  <div>
                    <label className="label">{tr`Si ripete`}</label>
                    <select
                      className="select"
                      aria-label={tr`Si ripete`}
                      value={m.repeat}
                      onChange={(e) => change({ repeat: e.target.value as EventForm['repeat'] })}
                    >
                      <option value="">{tr`Mai`}</option>
                      {initial.repeat === 'custom' && (
                        <option value="custom">{tr`Come ora (regola particolare)`}</option>
                      )}
                      {REPEAT.map(([v, n]) => (
                        <option key={v} value={v}>
                          {n}
                        </option>
                      ))}
                    </select>
                  </div>
                  {m.repeat && m.repeat !== 'custom' && (
                    <div>
                      <label className="label">{tr`Fino al (facoltativo)`}</label>
                      <input
                        className="input"
                        type="date"
                        aria-label={tr`Fino al`}
                        min={ofSeries ? undefined : m.fromDay}
                        value={m.repeatUntil}
                        onChange={(e) => change({ repeatUntil: e.target.value })}
                      />
                    </div>
                  )}
                </div>
              )}
              {ofSeries && !m.repeat && (
                <div className="hint">{tr`Resta solo questo appuntamento: le altre volte, anche quelle passate, spariscono.`}</div>
              )}
              <Reminders allDay={m.allDay} value={m.reminders} onChange={(reminders) => change({ reminders })} />
              <div>
                <label className="label">{tr`Calendario`}</label>
                {event ? (
                  <div>{calendars[0]?.name}</div>
                ) : (
                  <select
                    className="select"
                    value={m.calendarId}
                    onChange={(e) => change({ calendarId: e.target.value })}
                  >
                    {calendars.map((c) => (
                      <option key={c.id} value={c.id}>
                        {c.name}
                      </option>
                    ))}
                  </select>
                )}
              </div>
              <div>
                <label className="label" htmlFor="luogo">{tr`Luogo`}</label>
                <PlaceField id="luogo" value={m.location} onChange={(location) => change({ location })} />
              </div>
              {invite && (
                <div className="invita">
                  <AddressInput label={tr`Invita`} value={m.guests} onChange={(guests) => change({ guests })} />
                  {!!m.guests.trim() &&
                    (google ? (
                      <div className="hint">{tr`Gli inviti li manda Google, dal tuo indirizzo.`}</div>
                    ) : (
                      !event?.guests.length &&
                      mailboxes.length > 1 && (
                        <select
                          className="select"
                          aria-label={tr`Gli inviti partono da`}
                          value={m.from || mailboxes[0]!.id}
                          onChange={(e) => change({ from: e.target.value })}
                        >
                          {mailboxes.map((c) => (
                            <option key={c.id} value={c.id}>{tr`Da ${c.email}`}</option>
                          ))}
                        </select>
                      )
                    ))}
                </div>
              )}
              <div>
                <label className="label">{tr`Note`}</label>
                <textarea
                  className="input area"
                  rows={4}
                  value={m.description}
                  onChange={(e) => change({ description: e.target.value })}
                />
              </div>
            </>
          )}
          {!!event?.guests.length && <Guests guests={event.guests} organizer={organize ? null : event.organizer} />}
        </div>
        <div className="dialog-foot">
          {asks ? (
            <>
              <span className="grow">
                {ofSeries || event?.recurring ? tr`Eliminare…` : tr`Eliminare questo evento?`}
              </span>
              <button type="button" className="btn ghost" onClick={() => setAsks(false)}>{tr`No`}</button>
              {event?.recurring && (
                <button
                  type="button"
                  className="btn danger"
                  disabled={busy}
                  onClick={() => erase(true)}
                >{tr`Solo questa volta`}</button>
              )}
              <button type="button" className="btn danger" disabled={busy} onClick={() => erase(false)}>
                {event?.recurring ? tr`Tutta la serie` : tr`Elimina`}
              </button>
            </>
          ) : (
            <>
              <span className="grow error-text" role="alert">
                {error}
              </span>
              {event?.editable && (
                <button
                  type="button"
                  className="btn danger"
                  disabled={busy}
                  onClick={() => setAsks(true)}
                >{tr`Elimina`}</button>
              )}
              <button type="button" className="btn ghost" onClick={close}>
                {reads ? tr`Chiudi` : tr`Annulla`}
              </button>
              {!reads && (
                <button type="submit" className="btn primary" disabled={busy}>
                  {busy ? tr`Salvo…` : tr`Salva`}
                </button>
              )}
            </>
          )}
        </div>
      </form>
    </div>
  );
}
