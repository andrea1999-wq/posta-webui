import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Bell, Check, CircleHelp, Clock, X } from 'lucide-react';
import { useEffect, useState, type ReactNode } from 'react';
import type { CalendarEvent, CalendarView as Calendario, EventRepeat, Guest, MessageRef } from '../../../shared/types';
import { api } from '../api';
import { bersaglio, conInizio, daModulo, FUSO, MAX_PROMEMORIA, moduloProposto, nomeGiorno, nomePromemoria, promemoriaOfferti, promemoriaSolito, quando, ricordaPromemoria, type Modulo } from '../calendar';
import { conferma } from '../dialogs';
import { useAccounts, useCalendars } from '../hooks';
import { tr } from '../language';
import { maiuscola, refKey } from '../util';
import { Collegamenti } from './EventLinks';
import { AddressInput } from './Composer';
import { scrivibili } from './Invite';

const RIPETI: [EventRepeat, string][] = [['daily', tr`Ogni giorno`], ['weekly', tr`Ogni settimana`], ['monthly', tr`Ogni mese`], ['yearly', tr`Ogni anno`]];

/** An event's form, to create or change it. */
export function EventDialog({ evento, iniziale, calendari, onClose, onFatto }: { evento: CalendarEvent | null; iniziale: Modulo; calendari: Calendario[]; onClose: () => void; onFatto: (testo: string, giorno?: string) => void }) {
  const [m, setM] = useState(iniziale);
  const [busy, setBusy] = useState(false);
  const [errore, setErrore] = useState('');
  const [chiede, setChiede] = useState(false);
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
        localStorage.setItem('ultimoCalendario', m.calendarId);
        ricordaPromemoria(m);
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
              <div>{maiuscola(nomeGiorno(m.dal, { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }))}<br />{quando(evento)}</div>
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
              <label className="check"><input type="checkbox" checked={m.allDay} onChange={(e) => cambia({ allDay: e.target.checked, reminders: !m.reminders.length ? [] : e.target.checked ? [900] : promemoriaSolito() })} /> {tr`Tutto il giorno`}</label>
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
              <Promemoria m={m} onChange={(reminders) => cambia({ reminders })} />
              <div>
                <label className="label">{tr`Calendario`}</label>
                {evento ? <div>{calendari[0]?.name}</div> : (
                  <select className="select" value={m.calendarId} onChange={(e) => cambia({ calendarId: e.target.value })}>
                    {calendari.map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
                  </select>
                )}
              </div>
              <div>
                <label className="label">{tr`Luogo`}</label>
                <input className="input" maxLength={1000} value={m.location} onChange={(e) => cambia({ location: e.target.value })} />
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
          {!!evento?.guests.length && (
            <div>
              <span className="label">{tr`Risposte`}</span>
              <div className="invitati">
                {evento.guests.map((g) => (
                  <div key={g.address} className={`invitato ${g.state}`} title={g.address}>
                    {STATI[g.state].icona} <span className="grow">{g.name || g.address}</span> <span className="muted">{STATI[g.state].nome}</span>
                  </div>
                ))}
              </div>
              {evento.organizer && !organizza && <div className="hint">{tr`Organizza ${evento.organizer}`}</div>}
            </div>
          )}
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

const STATI: Record<Guest['state'], { icona: ReactNode; nome: string }> = {
  accepted: { icona: <Check size={15} />, nome: tr`Ci sarà` },
  declined: { icona: <X size={15} />, nome: tr`Non ci sarà` },
  tentative: { icona: <CircleHelp size={15} />, nome: tr`Forse` },
  waiting: { icona: <Clock size={15} />, nome: tr`Non ha ancora risposto` },
};

function Promemoria({ m, onChange }: { m: Modulo; onChange: (l: number[]) => void }) {
  const liberi = promemoriaOfferti(m.allDay).filter((n) => !m.reminders.includes(n));
  return (
    <div>
      <label className="label">{tr`Promemoria`}</label>
      <div className="promemoria">
        {m.reminders.map((n) => (
          <button type="button" key={n} className="btn" title={tr`Togli`} aria-label={tr`Togli: ${nomePromemoria(n, m.allDay)}`} onClick={() => onChange(m.reminders.filter((x) => x !== n))}>
            <Bell size={14} /> {nomePromemoria(n, m.allDay)} <X size={14} />
          </button>
        ))}
        {m.reminders.length < MAX_PROMEMORIA && (
          <select className="select" aria-label={tr`Aggiungi un promemoria`} value="" onChange={(e) => onChange([...m.reminders, Number(e.target.value)].sort((a, b) => a - b))}>
            <option value="" disabled>{m.reminders.length ? tr`Aggiungine un altro…` : tr`Nessuno: aggiungine uno…`}</option>
            {liberi.map((n) => <option key={n} value={n}>{nomePromemoria(n, m.allDay)}</option>)}
          </select>
        )}
      </div>
    </div>
  );
}

/** The form filled in with what a message says. */
export function EventFromMessage({ msgRef, onClose }: { msgRef: MessageRef; onClose: (detto?: string) => void }) {
  const qc = useQueryClient();
  const calendari = scrivibili(useCalendars(true).data);
  const letto = useQuery({ queryKey: ['message-event', refKey(msgRef)], queryFn: () => api.messageEvent(msgRef), staleTime: Infinity, retry: false });
  if (!letto.isSuccess || !calendari.length) {
    return (
      <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
        <div className="dialog evento" role="dialog" aria-modal="true" aria-label={tr`Nuovo evento`}>
          <div className="dialog-body">{letto.error ? <div className="error-text" role="alert">{(letto.error as Error).message}</div> : <div className="row"><div className="spinner" /> {tr`Cerco giorno e ora nel messaggio…`}</div>}</div>
          <div className="dialog-foot"><span className="grow" /><button className="btn ghost" onClick={() => onClose()}>{tr`Chiudi`}</button></div>
        </div>
      </div>
    );
  }
  const ultimo = localStorage.getItem('ultimoCalendario');
  const c = calendari.find((x) => x.id === ultimo) ?? calendari.find((x) => x.visible) ?? calendari[0]!;
  return (
    <EventDialog
      evento={null}
      iniziale={moduloProposto(letto.data, c.id)}
      calendari={calendari}
      onClose={() => onClose()}
      onFatto={(testo) => {
        void qc.invalidateQueries({ queryKey: ['events'] });
        onClose(testo);
      }}
    />
  );
}
