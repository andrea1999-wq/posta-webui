import { useQueryClient } from '@tanstack/react-query';
import { Bell, CalendarPlus, ChevronLeft, ChevronRight, Lock, Menu, Plus, Search, Settings2, X } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import type { CalendarEvent, CalendarSource, CalendarView as Calendario } from '../../../../shared/types';
import { api } from '../../core/api';
import { useCalendars, useEvents, useMe } from '../../core/hooks';
import { tr } from '../../core/language';
import { calendarioSolito, chiaveEvento, eventiDelGiorno, GIORNI_ELENCO, giorniVista, giornoDi, nomeGiorno, periodo, piuGiorni, piuMesi, scrivibili as daScrivere, vistaDiPrima, type Vista } from '../calendar';
import { moduloDi, moduloNuovo, type Modulo } from '../eventForm';
import { useDragEvents } from '../useDragEvents';
import { EventDialog } from './EventDialog';
import { tinta, Voce } from './EventRow';
import { Trovati } from './EventSearch';
import { Mese, type ViewProps } from './MonthView';
import { Settimana } from './WeekView';

const VISTE: [Vista, string][] = [['mese', tr`Mese`], ['settimana', tr`Settimana`], ['elenco', tr`Elenco`]];
const maiuscola = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/** Today, updated by itself when midnight passes. */
function useOggi() {
  const [oggi, setOggi] = useState(() => giornoDi(new Date()));
  useEffect(() => {
    const t = setInterval(() => setOggi(giornoDi(new Date())), 30_000);
    return () => clearInterval(t);
  }, []);
  return oggi;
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
  const oggi = useOggi();
  const fonti = useCalendars(true);
  const calendari = useMemo(() => new Map((fonti.data ?? []).flatMap((f) => f.calendars.map((c) => [c.id, c] as const))), [fonti.data]);
  const [vista, setVista] = useState<Vista>(vistaDiPrima);
  useEffect(() => localStorage.setItem('vistaCalendario', vista), [vista]);
  const [giorno, setGiorno] = useState(day ?? oggi);
  useEffect(() => {
    if (day) setGiorno(day);
  }, [day]);
  /** `null`: not searching. */
  const [cerca, setCerca] = useState<string | null>(null);
  const [parole, setParole] = useState('');
  useEffect(() => {
    const t = window.setTimeout(() => setParole((cerca ?? '').trim()), 300);
    return () => window.clearTimeout(t);
  }, [cerca]);
  const [aperto, setAperto] = useState<{ evento: CalendarEvent } | { nuovo: Modulo } | null>(null);

  const giorni = useMemo(() => giorniVista(vista, giorno), [vista, giorno]);
  const [inizio, fine] = periodo(giorni);
  const eventi = useEvents(inizio, fine, calendari.size > 0);
  const { lista, afferra, afferraGiorno } = useDragEvents(calendari.size ? (eventi.data?.events ?? []) : [], onToast);
  const scrivibili = daScrivere(fonti.data);
  const soliti = useMe().data?.preferences.calendarAlerts;
  const colore = (e: CalendarEvent) => calendari.get(e.calendarId)?.color;

  const sposta = (n: number) => setGiorno((g) => (vista === 'mese' ? piuMesi(g, n) : piuGiorni(g, n * (vista === 'settimana' ? 7 : GIORNI_ELENCO))));
  const nuovo = (g: string, alle?: number) => {
    if (!scrivibili.length) return onToast(calendari.size ? tr`I calendari collegati si possono solo leggere.` : tr`Prima collega un calendario.`, true);
    setAperto({ nuovo: moduloNuovo(g, calendarioSolito(scrivibili)!.id, new Date(), alle, soliti) });
  };
  const accendi = async (c: Calendario) => {
    try {
      qc.setQueryData<CalendarSource[]>(['calendars'], await api.updateCalendar({ ...c, visible: !c.visible }));
      await qc.invalidateQueries({ queryKey: ['events'] });
    } catch (err) {
      onToast((err as Error).message, true);
    }
  };

  const titolo = vista === 'mese' ? nomeGiorno(giorno, { month: 'long', year: 'numeric' }) : vista === 'settimana' ? `${nomeGiorno(giorni[0]!, { day: 'numeric', month: 'short' })} – ${nomeGiorno(giorni[6]!, { day: 'numeric', month: 'short', year: 'numeric' })}` : tr`Dal ${nomeGiorno(giorno, { day: 'numeric', month: 'long' })}`;
  const delGiorno = eventiDelGiorno(lista, giorno);
  const comuni: ViewProps = { giorni, giorno, oggi, lista, colore, onGiorno: setGiorno, onNuovo: nuovo, onApri: (evento) => setAperto({ evento }), onAfferraGiorno: afferraGiorno };

  return (
    <main className="pane calendario">
      <div className="cal-testa">
        <button className="icon-btn mobile-only" title={tr`Account e cartelle`} aria-label={tr`Account e cartelle`} onClick={onMenu}><Menu size={25} /></button>
        {cerca === null ? <h1>{maiuscola(titolo)}</h1> : (
          <div className="cal-cerca">
            <Search size={17} />
            <input className="input" type="search" autoFocus maxLength={200} placeholder={tr`Cerca fra gli appuntamenti`} aria-label={tr`Cerca fra gli appuntamenti`} value={cerca} onChange={(e) => setCerca(e.target.value)} onKeyDown={(e) => e.key === 'Escape' && setCerca(null)} />
          </div>
        )}
        {calendari.size > 0 && (
          <button className="icon-btn" title={cerca === null ? tr`Cerca` : tr`Chiudi la ricerca`} aria-label={cerca === null ? tr`Cerca` : tr`Chiudi la ricerca`} onClick={() => setCerca(cerca === null ? '' : null)}>{cerca === null ? <Search size={18} /> : <X size={18} />}</button>
        )}
        {eventi.isFetching && <div className="spinner" />}
        <button className="btn" onClick={() => { setGiorno(oggi); setCerca(null); }}>{tr`Oggi`}</button>
        <button className="icon-btn" title={tr`Indietro`} onClick={() => sposta(-1)}><ChevronLeft size={19} /></button>
        <button className="icon-btn" title={tr`Avanti`} onClick={() => sposta(1)}><ChevronRight size={19} /></button>
        <div className="segmented cal-viste">
          {VISTE.map(([v, nome]) => (
            <button key={v} className={vista === v ? 'on' : ''} aria-pressed={vista === v} onClick={() => { setVista(v); setCerca(null); }}>{nome}</button>
          ))}
        </div>
        <button className="btn primary desktop-only" onClick={() => nuovo(giorno)}><Plus size={15} /> {tr`Evento`}</button>
      </div>
      {(fonti.error || eventi.error) && <div className="banner error">{((fonti.error ?? eventi.error) as Error).message}</div>}
      {eventi.data?.errors.map((e) => <div className="banner error" key={e.calendarId}>{e.name}: {e.error}</div>)}
      {fonti.isSuccess && calendari.size === 0 ? (
        <div className="empty-reader">
          <div>
            <CalendarPlus size={40} />
            <p>{tr`Ancora nessun calendario.`}</p>
            <button className="btn primary" onClick={onManage}>{tr`Collega un calendario`}</button>
          </div>
        </div>
      ) : cerca !== null ? (
        <div className="cal-corpo solo-elenco"><Trovati q={parole} colore={colore} onApri={(evento) => setAperto({ evento })} /></div>
      ) : (
        <div className={`cal-corpo ${vista === 'elenco' ? 'solo-elenco' : ''}`}>
          {vista === 'mese' && <Mese {...comuni} />}
          {vista === 'settimana' && <Settimana {...comuni} onAfferra={afferra} />}
          {vista === 'elenco' && (
            <div className="elenco">
              {giorni.map((g) => {
                const l = eventiDelGiorno(lista, g);
                return l.length ? (
                  <section key={g}>
                    <h2 className={g === oggi ? 'oggi' : ''}>{g === oggi ? tr`Oggi, ${nomeGiorno(g)}` : maiuscola(nomeGiorno(g))}</h2>
                    {l.map((e) => <Voce key={chiaveEvento(e)} e={e} colore={colore(e)} onApri={(evento) => setAperto({ evento })} />)}
                  </section>
                ) : null;
              })}
              {!lista.length && !eventi.isFetching && <div className="muted">{tr`Niente in programma nelle prossime sei settimane.`}</div>}
            </div>
          )}
          <aside className="cal-lato">
            {vista !== 'elenco' && (
              <section>
                <h2>{giorno === oggi ? tr`Oggi, ${nomeGiorno(giorno)}` : maiuscola(nomeGiorno(giorno))}</h2>
                {delGiorno.map((e) => <Voce key={chiaveEvento(e)} e={e} colore={colore(e)} onApri={(evento) => setAperto({ evento })} />)}
                {!delGiorno.length && <div className="muted">{tr`Niente in programma.`}</div>}
              </section>
            )}
            <section>
              <h2>
                {tr`Calendari`}
                <span className="cal-gestisci">
                  <button className="icon-btn" title={tr`Notifiche del calendario`} aria-label={tr`Notifiche del calendario`} onClick={onSettings}><Bell size={16} /></button>
                  <button className="icon-btn" title={tr`Gestisci i calendari`} aria-label={tr`Gestisci i calendari`} onClick={onManage}><Settings2 size={16} /></button>
                </span>
              </h2>
              {[...calendari.values()].map((c) => (
                <label className="check cal-scelta" key={c.id} style={tinta(c.color)}>
                  <input type="checkbox" checked={c.visible} onChange={() => void accendi(c)} /> <span>{c.name}</span>
                  {!c.writable && <Lock size={12} aria-label={tr`Sola lettura`} />}
                </label>
              ))}
            </section>
          </aside>
        </div>
      )}
      {calendari.size > 0 && <button className="fab mobile-only" title={tr`Nuovo evento`} onClick={() => nuovo(giorno)}><Plus size={24} /></button>}
      {aperto && (
        <EventDialog
          key={'evento' in aperto ? aperto.evento.href + aperto.evento.start : 'nuovo'}
          evento={'evento' in aperto ? aperto.evento : null}
          iniziale={'evento' in aperto ? moduloDi(aperto.evento) : aperto.nuovo}
          calendari={'evento' in aperto ? [...calendari.values()].filter((c) => c.id === aperto.evento.calendarId) : scrivibili}
          onClose={() => setAperto(null)}
          onFatto={(testo, g) => {
            setAperto(null);
            if (g) setGiorno(g);
            onToast(testo);
            void qc.invalidateQueries({ queryKey: ['events'] });
          }}
        />
      )}
    </main>
  );
}
