import { X } from 'lucide-react';
import { useEffect, useState } from 'react';
import type { CalendarEvent, CalendarView as Calendario, EventRepeat } from '../../../../shared/types';
import { api } from '../../core/api';
import { conferma } from '../../core/dialogs';
import { useAccounts, useCalendars, useMe } from '../../core/hooks';
import { tr } from '../../core/language';
import { AddressInput } from '../../writing/components/Recipients';
import { bersaglio, FUSO, nomeGiorno, quando, ricordaCalendario } from '../calendar';
import { conInizio, daModulo, type Modulo } from '../eventForm';
import { SOLITI } from '../reminders';
import { Collegamenti } from './EventLinks';
import { Invitati } from './GuestList';
import { PlaceField } from './PlaceField';
import { Promemoria } from './RemindersField';

const RIPETI: [EventRepeat, string][] = [['daily', tr`Ogni giorno`], ['weekly', tr`Ogni settimana`], ['monthly', tr`Ogni mese`], ['yearly', tr`Ogni anno`]];

/** An event's form, to create or change it. */
export function EventDialog({ evento, iniziale, calendari, onClose, onFatto }: { evento: CalendarEvent | null; iniziale: Modulo; calendari: Calendario[]; onClose: () => void; onFatto: (testo: string, giorno?: string) => void }) {
  const [m, setM] = useState(iniziale);
  const [busy, setBusy] = useState(false);
  const [errore, setErrore] = useState('');
  const [chiede, setChiede] = useState(false);
  const soliti = useMe().data?.preferences.calendarAlerts ?? SOLITI;
  const caselle = useAccounts(true).data ?? [];
  const fonte = useCalendars(true).data?.find((f) => f.calendars.some((c) => c.id === m.calendarId));
  const google = fonte?.kind === 'google';
  // Whoever was invited by others can't invite in their place.
  const organizza = !evento?.organizer || [...caselle.map((a) => a.email), ...(google ? [fonte.user] : [])].some((a) => a.toLowerCase() === evento.organizer!.toLowerCase());
  const invita = organizza && !evento?.recurrenceId && (google || caselle.length > 0);
  const cambia = (p: Partial<Modulo>) => setM((x) => ({ ...x, ...p }));
  const legge = !!evento && !evento.editable;
  const daSerie = !!evento?.recurring && !evento.recurrenceId;
  const fai = async (f: () => Promise<void>) => {
    setBusy(true);
    setErrore('');
    try {
      await f();
    } catch (err) {
      setErrore((err as Error).message);
      setBusy(false);
    }
  };
  const salva = () => {
    const r = daModulo(m, evento ? iniziale : undefined);
    if ('errore' in r) return setErrore(r.errore);
    void fai(async () => {
      if (evento) await api.updateEvent(bersaglio(evento), r.evento);
      else {
        await api.createEvent(m.calendarId, r.evento);
        ricordaCalendario(m.calendarId);
      }
      onFatto(evento ? tr`Evento aggiornato` : tr`Evento creato`, m.dal);
    });
  };
  const elimina = (uno: boolean) =>
    void fai(async () => {
      await api.deleteEvent(bersaglio(evento!), uno, FUSO);
      onFatto(tr`Evento eliminato`);
    });
  const chiudi = async () => {
    if (JSON.stringify(m) === JSON.stringify(iniziale) || (await conferma(tr`Buttare le modifiche?`, tr`Butta via`, { pericolo: true }))) onClose();
  };
  useEffect(() => {
    const k = (e: KeyboardEvent) => e.key === 'Escape' && chiudi();
    window.addEventListener('keydown', k);
    return () => window.removeEventListener('keydown', k);
  });

  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && chiudi()}>
      <form
        className="dialog evento"
        role="dialog"
        aria-modal="true"
        onSubmit={(e) => {
          e.preventDefault();
          if (!legge) salva();
        }}
      >
        <div className="dialog-head">
          <h2>{legge ? evento.title || tr`(senza titolo)` : evento ? tr`Modifica evento` : tr`Nuovo evento`}</h2>
          <button type="button" className="icon-btn" onClick={chiudi} title={tr`Chiudi`}><X size={17} /></button>
        </div>
        <div className="dialog-body">
          {legge ? (
            <>
              <div>{nomeGiorno(m.dal, { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' })}<br />{quando(evento)}</div>
              <Collegamenti join={evento.join} location={evento.location} />
              {evento.location && <div><span className="label">{tr`Luogo`}</span>{evento.location}</div>}
              {evento.description && <div><span className="label">{tr`Note`}</span><div className="evento-note">{evento.description}</div></div>}
              <div className="hint">{tr`${calendari[0]?.name}: questo calendario si può solo leggere.`}</div>
            </>
          ) : (
            <>
              {daSerie && <div className="banner">{tr`Fa parte di una serie: le modifiche valgono per tutte le volte.`}</div>}
              {evento?.recurrenceId && <div className="banner">{tr`È una volta cambiata a mano: le modifiche valgono solo per questa.`}</div>}
              {evento && <Collegamenti join={evento.join} location={evento.location} />}
              {evento && organizza && !!evento.guests.length && <div className="banner">{tr`Se cambi giorno, ora o luogo, gli invitati ricevono un avviso.`}</div>}
              <input className="input grande" aria-label={tr`Titolo`} placeholder={tr`Titolo`} autoFocus={!evento} maxLength={500} value={m.title} onChange={(e) => cambia({ title: e.target.value })} />
              <label className="check"><input type="checkbox" checked={m.allDay} onChange={(e) => cambia({ allDay: e.target.checked, reminders: e.target.checked ? soliti.allDay : soliti.timed })} /> {tr`Tutto il giorno`}</label>
              <div className="grid2">
                <div>
                  <label className="label">{tr`Inizio`}</label>
                  <div className="data-ora">
                    <input className="input" type="date" aria-label={tr`Giorno di inizio`} required value={m.dal} onChange={(e) => setM(conInizio(m, e.target.value, m.alleDa))} />
                    {!m.allDay && <input className="input" type="time" aria-label={tr`Ora di inizio`} required value={m.alleDa} onChange={(e) => setM(conInizio(m, m.dal, e.target.value))} />}
                  </div>
                </div>
                <div>
                  <label className="label">{tr`Fine`}</label>
                  <div className="data-ora">
                    <input className="input" type="date" aria-label={tr`Giorno di fine`} required value={m.al} onChange={(e) => cambia({ al: e.target.value })} />
                    {!m.allDay && <input className="input" type="time" aria-label={tr`Ora di fine`} required value={m.alleA} onChange={(e) => cambia({ alleA: e.target.value })} />}
                  </div>
                </div>
              </div>
              {!evento?.recurrenceId && (
                <div className="grid2">
                  <div>
                    <label className="label">{tr`Si ripete`}</label>
                    <select className="select" aria-label={tr`Si ripete`} value={m.repeat} onChange={(e) => cambia({ repeat: e.target.value as Modulo['repeat'] })}>
                      <option value="">{tr`Mai`}</option>
                      {iniziale.repeat === 'custom' && <option value="custom">{tr`Come ora (regola particolare)`}</option>}
                      {RIPETI.map(([v, n]) => <option key={v} value={v}>{n}</option>)}
                    </select>
                  </div>
                  {m.repeat && m.repeat !== 'custom' && (
                    <div>
                      <label className="label">{tr`Fino al (facoltativo)`}</label>
                      <input className="input" type="date" aria-label={tr`Fino al`} min={daSerie ? undefined : m.dal} value={m.repeatUntil} onChange={(e) => cambia({ repeatUntil: e.target.value })} />
                    </div>
                  )}
                </div>
              )}
              {daSerie && !m.repeat && <div className="hint">{tr`Resta solo questo appuntamento: le altre volte, anche quelle passate, spariscono.`}</div>}
              <Promemoria allDay={m.allDay} value={m.reminders} onChange={(reminders) => cambia({ reminders })} />
              <div>
                <label className="label">{tr`Calendario`}</label>
                {evento ? <div>{calendari[0]?.name}</div> : (
                  <select className="select" value={m.calendarId} onChange={(e) => cambia({ calendarId: e.target.value })}>
                    {calendari.map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
                  </select>
                )}
              </div>
              <div>
                <label className="label" htmlFor="luogo">{tr`Luogo`}</label>
                <PlaceField id="luogo" value={m.location} onChange={(location) => cambia({ location })} />
              </div>
              {invita && (
                <div className="invita">
                  <AddressInput label={tr`Invita`} value={m.guests} onChange={(guests) => cambia({ guests })} />
                  {!!m.guests.trim() && (google ? <div className="hint">{tr`Gli inviti li manda Google, dal tuo indirizzo.`}</div> : !evento?.guests.length && caselle.length > 1 && (
                    <select className="select" aria-label={tr`Gli inviti partono da`} value={m.from || caselle[0]!.id} onChange={(e) => cambia({ from: e.target.value })}>
                      {caselle.map((c) => <option key={c.id} value={c.id}>{tr`Da ${c.email}`}</option>)}
                    </select>
                  ))}
                </div>
              )}
              <div>
                <label className="label">{tr`Note`}</label>
                <textarea className="input area" rows={4} value={m.description} onChange={(e) => cambia({ description: e.target.value })} />
              </div>
            </>
          )}
          {!!evento?.guests.length && <Invitati guests={evento.guests} organizer={organizza ? null : evento.organizer} />}
        </div>
        <div className="dialog-foot">
          {chiede ? (
            <>
              <span className="grow">{daSerie || evento?.recurring ? tr`Eliminare…` : tr`Eliminare questo evento?`}</span>
              <button type="button" className="btn ghost" onClick={() => setChiede(false)}>{tr`No`}</button>
              {evento?.recurring && <button type="button" className="btn danger" disabled={busy} onClick={() => elimina(true)}>{tr`Solo questa volta`}</button>}
              <button type="button" className="btn danger" disabled={busy} onClick={() => elimina(false)}>{evento?.recurring ? tr`Tutta la serie` : tr`Elimina`}</button>
            </>
          ) : (
            <>
              <span className="grow error-text" role="alert">{errore}</span>
              {evento?.editable && <button type="button" className="btn danger" disabled={busy} onClick={() => setChiede(true)}>{tr`Elimina`}</button>}
              <button type="button" className="btn ghost" onClick={chiudi}>{legge ? tr`Chiudi` : tr`Annulla`}</button>
              {!legge && <button type="submit" className="btn primary" disabled={busy}>{busy ? tr`Salvo…` : tr`Salva`}</button>}
            </>
          )}
        </div>
      </form>
    </div>
  );
}
