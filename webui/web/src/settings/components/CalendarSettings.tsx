import type { CalendarAlerts, Preferences } from '../../../../shared/types';
import { writable } from '../../calendar/calendar';
import { Reminders } from '../../calendar/components/RemindersField';
import { useCalendars } from '../../core/hooks';
import { tr } from '../../core/language';
import { DevicePush } from './DevicePush';

const LATE = [0, 15, 60, 240, 1440];
const REFRESH = [5, 10, 15, 30, 60, 120];
const minutes = (n: number) =>
  n < 60 ? tr`${n} minuti` : n === 60 ? tr`Un'ora` : n === 1440 ? tr`Un giorno` : tr`${n / 60} ore`;
/** The offered values, plus the one in use if it came from elsewhere. */
const offered = (l: number[], current: number) => [...new Set([...l, current])].sort((a, b) => a - b);

/** Everything about the appointments' notices, apart from those of the mail, and where invitations go. */
export function CalendarSettings({ prefs, save }: { prefs: Preferences; save: (p: Preferences) => Promise<void> }) {
  const sources = useCalendars(true).data ?? [];
  const calendars = sources.flatMap((s) => s.calendars);
  const alerts = prefs.calendarAlerts;
  const change = (c: Partial<CalendarAlerts>) => void save({ ...prefs, calendarAlerts: { ...alerts, ...c } });
  const mute = (id: string, on: boolean) =>
    change({ muted: on ? alerts.muted.filter((x) => x !== id) : [...alerts.muted, id] });

  return (
    <>
      <DevicePush calendar />
      <div>
        <label className="check">
          <input type="checkbox" checked={alerts.enabled} onChange={(e) => change({ enabled: e.target.checked })} />
          {tr`Avvisami degli appuntamenti`}
        </label>
        <div className="hint">{tr`Arrivano anche con Posta aperta. Non dipendono dalle notifiche della posta.`}</div>
      </div>
      {alerts.enabled && (
        <>
          <div>
            <label className="label" htmlFor="calendar-content">{tr`Cosa mostrano`}</label>
            <select
              id="calendar-content"
              className="select"
              value={alerts.content}
              onChange={(e) => change({ content: e.target.value as CalendarAlerts['content'] })}
            >
              <option value="full">{tr`Titolo, ora e luogo`}</option>
              <option value="minimal">{tr`Con privacy: solo “Appuntamento” e fra quanto`}</option>
            </select>
          </div>
          <Reminders
            name={tr`Promemoria dei nuovi eventi`}
            allDay={false}
            value={alerts.timed}
            onChange={(timed) => change({ timed })}
          />
          <Reminders
            name={tr`Se durano tutto il giorno`}
            allDay
            value={alerts.allDay}
            onChange={(allDay) => change({ allDay })}
          />
          <div>
            <label className="check">
              <input type="checkbox" checked={alerts.forAll} onChange={(e) => change({ forAll: e.target.checked })} />
              {tr`Usali anche per gli eventi senza promemoria`}
            </label>
            <div className="hint">{tr`Per quelli creati altrove, per esempio in Google Calendar o in un calendario che si può solo leggere.`}</div>
          </div>
          {calendars.length > 0 && (
            <div className="quali-calendari">
              <label className="label">{tr`Quali calendari avvisano`}</label>
              {calendars.map((c) => (
                <label className="check" key={c.id}>
                  <input
                    type="checkbox"
                    checked={!alerts.muted.includes(c.id)}
                    onChange={(e) => mute(c.id, e.target.checked)}
                  />
                  {c.name}
                </label>
              ))}
              <div className="hint">{tr`Un calendario nascosto non avvisa comunque.`}</div>
            </div>
          )}
          <div className="grid2">
            <div>
              <label
                className="label"
                htmlFor="calendar-late"
              >{tr`Se il server era spento, avvisa in ritardo fino a`}</label>
              <select
                id="calendar-late"
                className="select"
                value={alerts.lateMinutes}
                onChange={(e) => change({ lateMinutes: Number(e.target.value) })}
              >
                {offered(LATE, alerts.lateMinutes).map((n) => (
                  <option key={n} value={n}>
                    {n ? minutes(n) : tr`Mai in ritardo`}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="label" htmlFor="calendar-refresh">{tr`Rileggi i calendari ogni`}</label>
              <select
                id="calendar-refresh"
                className="select"
                value={alerts.refreshMinutes}
                onChange={(e) => change({ refreshMinutes: Number(e.target.value) })}
              >
                {offered(REFRESH, alerts.refreshMinutes).map((n) => (
                  <option key={n} value={n}>
                    {minutes(n)}
                  </option>
                ))}
              </select>
            </div>
          </div>
        </>
      )}
      <div>
        <label className="label" htmlFor="invite-target">{tr`Gli appuntamenti ricevuti per posta vanno in`}</label>
        <select
          id="invite-target"
          className="select"
          value={prefs.inviteTarget}
          onChange={(e) => void save({ ...prefs, inviteTarget: e.target.value })}
        >
          <option value="">{tr`Chiedi ogni volta`}</option>
          {writable(sources).map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
            </option>
          ))}
          <option value="app">{tr`Un'altra app`}</option>
        </select>
      </div>
    </>
  );
}
