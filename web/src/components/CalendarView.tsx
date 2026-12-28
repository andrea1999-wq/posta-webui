import { useQuery, useQueryClient } from '@tanstack/react-query';
import { CalendarPlus, ChevronLeft, ChevronRight, Menu, Lock, MapPin, Plus, Repeat, Search, Settings2, Video, X } from 'lucide-react';
import { useEffect, useMemo, useRef, useState, type CSSProperties, type PointerEvent as ReactPointerEvent } from 'react';
import { conferma } from '../dialogs';
import type { CalendarEvent, CalendarSource, CalendarView as Calendario } from '../../../shared/types';
import { api } from '../api';
import { allungato, bersaglio, chiaveEvento, daSpostare, eventiDelGiorno, giorniMese, giorniSettimana, giornoDi, moduloDi, moduloNuovo, nomeGiorno, ora, piuGiorni, piuMesi, posti, quando, dataDi, spostato, type Modulo } from '../calendar';
import { giornoSotto, trascina, usePaginaFerma } from '../drag';
import { useCalendars, useEvents } from '../hooks';
import { tr } from '../language';
import { daSchermo } from '../uiSize';
import { maiuscola } from '../util';
import { EventDialog } from './EventDialog';

type Vista = 'mese' | 'settimana' | 'elenco';
const VISTE: [Vista, string][] = [['mese', tr`Mese`], ['settimana', tr`Settimana`], ['elenco', tr`Elenco`]];
const GIORNI_ELENCO = 42;
const ALTEZZA_ORA = 46;

const tinta = (c: string | undefined) => ({ '--cal': c ?? 'var(--muted)' }) as CSSProperties;

/** Today, updated by itself when midnight passes. */
function useOggi() {
  const [oggi, setOggi] = useState(() => giornoDi(new Date()));
  useEffect(() => {
    const t = setInterval(() => setOggi(giornoDi(new Date())), 30_000);
    return () => clearInterval(t);
  }, []);
  return oggi;
}

function Voce({ e, colore, onApri, giorno }: { e: CalendarEvent; colore: string | undefined; onApri: (e: CalendarEvent) => void; /** Says the day too: outside a day's list. */ giorno?: boolean }) {
  return (
    <div className="voce-riga">
      <button className={`voce ${e.tentative ? 'forse' : ''}`} style={tinta(colore)} onClick={() => onApri(e)}>
        <span className="voce-ora">{giorno && `${nomeGiorno(e.allDay ? e.start.slice(0, 10) : giornoDi(new Date(e.start)), { weekday: 'short', day: 'numeric', month: 'long', year: 'numeric' })} · `}{quando(e)}</span>
        <span className="voce-titolo">
          {e.title || tr`(senza titolo)`} {e.recurring && <Repeat size={12} aria-label={tr`Si ripete`} />} {!e.editable && <Lock size={12} aria-label={tr`Sola lettura`} />}
        </span>
        {e.location && e.location !== e.join && (
          <span className="voce-dove">
            <MapPin size={12} /> {e.location}
          </span>
        )}
      </button>
      {e.join && <a className="icon-btn" href={e.join} target="_blank" rel="noopener noreferrer" title={tr`Partecipa`} aria-label={tr`Partecipa`}><Video size={18} /></a>}
    </div>
  );
}

/** What was found, from last year to next. */
function Trovati({ q, colore, onApri }: { q: string; colore: (e: CalendarEvent) => string | undefined; onApri: (e: CalendarEvent) => void }) {
  const r = useQuery({ queryKey: ['events', 'search', q], queryFn: () => api.searchEvents(q), enabled: q.length > 1, staleTime: 60_000, retry: false });
  const oggi = giornoDi(new Date());
  const l = r.data?.events ?? [];
  const dopo = l.filter((e) => e.end >= (e.allDay ? oggi : new Date().toISOString()));
  const prima = l.filter((e) => !dopo.includes(e)).reverse();
  return (
    <div className="elenco">
      {r.error && <div className="error-text" role="alert">{(r.error as Error).message}</div>}
      {r.data?.errors.map((e) => <div className="error-text" key={e.calendarId}>{e.name}: {e.error}</div>)}
      {([[tr`In arrivo`, dopo], [tr`Passati`, prima]] as const).map(([nome, voci]) => voci.length > 0 && (
        <section key={nome}>
          <h2>{nome}</h2>
          {voci.map((e) => <Voce key={chiaveEvento(e)} e={e} giorno colore={colore(e)} onApri={onApri} />)}
        </section>
      ))}
      {r.isFetching && !l.length && <div className="spinner" />}
      {!l.length && !r.isFetching && !r.error && <div className="muted">{q.length > 1 ? tr`Nessun appuntamento con queste parole, da un anno fa a fra un anno.` : tr`Scrivi un titolo, un luogo o una persona.`}</div>}
    </div>
  );
}

export function CalendarView({ day, onManage, onToast, onMenu }: { /** Where to open: it changes when a notice is tapped. */ day?: string; onManage: () => void; onToast: (text: string, error?: boolean) => void; onMenu: () => void }) {
  const qc = useQueryClient();
  const oggi = useOggi();
  usePaginaFerma();
  const fonti = useCalendars(true);
  const calendari = useMemo(() => new Map((fonti.data ?? []).flatMap((f) => f.calendars.map((c) => [c.id, c] as const))), [fonti.data]);
  const [vista, setVista] = useState<Vista>(() => {
    const v = localStorage.getItem('vistaCalendario');
    return VISTE.find(([x]) => x === v)?.[0] ?? 'mese';
  });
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
  /** The one being dragged, where it is now. */
  const [mosso, setMosso] = useState<{ chiave: string; start: string; end: string } | null>(null);
  const [aperto, setAperto] = useState<{ evento: CalendarEvent } | { nuovo: Modulo } | null>(null);

  const giorni = useMemo(() => (vista === 'mese' ? giorniMese(giorno) : vista === 'settimana' ? giorniSettimana(giorno) : Array.from({ length: GIORNI_ELENCO }, (_, i) => piuGiorni(giorno, i))), [vista, giorno]);
  const inizio = dataDi(giorni[0]!).toISOString();
  const fine = dataDi(piuGiorni(giorni.at(-1)!, 1)).toISOString();
  const eventi = useEvents(inizio, fine, calendari.size > 0);
  const tutti = calendari.size ? (eventi.data?.events ?? []) : [];
  const lista = mosso ? tutti.map((e) => (chiaveEvento(e) === mosso.chiave ? { ...e, start: mosso.start, end: mosso.end } : e)) : tutti;
  const scrivibili = [...calendari.values()].filter((c) => c.writable);
  const colore = (e: CalendarEvent) => calendari.get(e.calendarId)?.color;

  const sposta = (n: number) => setGiorno((g) => (vista === 'mese' ? piuMesi(g, n) : piuGiorni(g, n * (vista === 'settimana' ? 7 : GIORNI_ELENCO))));
  const nuovo = (g: string, alle?: number) => {
    if (!scrivibili.length) return onToast(calendari.size ? tr`I calendari collegati si possono solo leggere.` : tr`Prima collega un calendario.`, true);
    const ultimo = localStorage.getItem('ultimoCalendario');
    const c = scrivibili.find((x) => x.id === ultimo) ?? scrivibili.find((x) => x.visible) ?? scrivibili[0]!;
    setAperto({ nuovo: moduloNuovo(g, c.id, new Date(), alle) });
  };
  /** Grabs an event. `calcola`: where it goes, from how far the pointer went. */
  const afferra = (p: ReactPointerEvent, e: CalendarEvent, calcola: (dx: number, dy: number, x: number, y: number) => { start: string; end: string } | null) => {
    // While one is being saved the others wait: they still have the old version.
    const vero = tutti.find((x) => chiaveEvento(x) === chiaveEvento(e));
    if (!e.editable || mosso || !vero) return;
    let dove: { start: string; end: string } | null = null;
    trascina(p, {
      muovi: (dx, dy, x, y) => {
        dove = calcola(dx, dy, x, y) ?? dove;
        if (dove) setMosso({ chiave: chiaveEvento(vero), ...dove });
      },
      fine: (si) => void (si && dove && (dove.start !== vero.start || dove.end !== vero.end) ? salvaMosso(vero, dove) : setMosso(null)),
    });
  };
  const salvaMosso = async (e: CalendarEvent, dove: { start: string; end: string }) => {
    try {
      const serie = e.recurring && !e.recurrenceId;
      const testo = [serie && tr`Fa parte di una serie: si spostano tutte le volte.`, e.guests.length > 0 && tr`Gli invitati ricevono un avviso.`].filter(Boolean).join(' ');
      if (testo && !(await conferma(tr`Spostare “${e.title || tr`(senza titolo)`}”?`, tr`Sposta`, { testo }))) return;
      await api.updateEvent(bersaglio(e), daSpostare(e, dove));
      await qc.invalidateQueries({ queryKey: ['events'] });
      onToast(tr`Spostato: ${quando({ ...e, ...dove })}`);
    } catch (err) {
      onToast((err as Error).message, true);
      void qc.invalidateQueries({ queryKey: ['events'] });
    } finally {
      setMosso(null);
    }
  };
  /** By whole days, from the box where it was grabbed to the one under the pointer. */
  const afferraGiorno = (p: ReactPointerEvent, e: CalendarEvent, da: string) =>
    afferra(p, e, (_dx, _dy, x, y) => {
      const a = giornoSotto(x, y);
      return a ? spostato(e, Math.round((dataDi(a).getTime() - dataDi(da).getTime()) / 86_400_000)) : null;
    });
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
          {vista === 'mese' && (
            <div className="mese" style={{ gridTemplateRows: `auto repeat(${giorni.length / 7}, minmax(0, 1fr))` }}>
              {giorni.slice(0, 7).map((g) => <div key={g} className="mese-nome">{nomeGiorno(g, { weekday: 'short' })}</div>)}
              {giorni.map((g) => {
                const l = eventiDelGiorno(lista, g);
                const mostrati = l.length > 4 ? l.slice(0, 3) : l;
                return (
                  <div key={g} data-giorno={g} className={`casella ${g.slice(0, 7) === giorno.slice(0, 7) ? '' : 'fuori'} ${g === giorno ? 'scelta' : ''}`} onClick={() => setGiorno(g)} onDoubleClick={() => nuovo(g)}>
                    <button className={`numero ${g === oggi ? 'oggi' : ''}`} aria-label={`${nomeGiorno(g)}, ${l.length === 1 ? tr`1 evento` : tr`${l.length} eventi`}`} aria-pressed={g === giorno}>{Number(g.slice(8))}</button>
                    <div className="casella-eventi">
                      {mostrati.map((e) => (
                        <button
                          key={chiaveEvento(e)}
                          className={`pillola ${e.allDay ? 'piena' : ''} ${e.tentative ? 'forse' : ''}`}
                          style={tinta(colore(e))}
                          title={`${quando(e)} ${e.title}`}
                          onPointerDown={(p) => afferraGiorno(p, e, g)}
                          onClick={(x) => {
                            x.stopPropagation();
                            setAperto({ evento: e });
                          }}
                          onDoubleClick={(x) => x.stopPropagation()}
                        >
                          {!e.allDay && <span>{ora(e.start)}</span>} {e.title || tr`(senza titolo)`}
                        </button>
                      ))}
                      {l.length > mostrati.length && <span className="altri">{tr`altri ${l.length - mostrati.length}`}</span>}
                    </div>
                    <div className="puntini" aria-hidden>{l.slice(0, 4).map((e, i) => <i key={i} style={tinta(colore(e))} />)}</div>
                  </div>
                );
              })}
            </div>
          )}
          {vista === 'settimana' && <Settimana giorni={giorni} oggi={oggi} scelto={giorno} lista={lista} colore={colore} onGiorno={setGiorno} onNuovo={nuovo} onApri={(evento) => setAperto({ evento })} onAfferra={afferra} onAfferraGiorno={afferraGiorno} />}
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
                <button className="icon-btn" title={tr`Gestisci i calendari`} onClick={onManage}><Settings2 size={16} /></button>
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

function Settimana({ giorni, oggi, scelto, lista, colore, onGiorno, onNuovo, onApri, onAfferra, onAfferraGiorno }: { giorni: string[]; oggi: string; scelto: string; lista: CalendarEvent[]; colore: (e: CalendarEvent) => string | undefined; onGiorno: (g: string) => void; onNuovo: (g: string, alle?: number) => void; onApri: (e: CalendarEvent) => void; onAfferra: (p: ReactPointerEvent, e: CalendarEvent, calcola: (dx: number, dy: number, x: number, y: number) => { start: string; end: string } | null) => void; onAfferraGiorno: (p: ReactPointerEvent, e: CalendarEvent, da: string) => void }) {
  const box = useRef<HTMLDivElement>(null);
  // Opens on working hours, not at midnight.
  useEffect(() => {
    if (box.current) box.current.scrollTop = 7 * ALTEZZA_ORA;
  }, []);
  const [adesso, setAdesso] = useState(() => new Date());
  useEffect(() => {
    const t = setInterval(() => setAdesso(new Date()), 60_000);
    return () => clearInterval(t);
  }, []);
  /** Near the edges the hours scroll by themselves; it counts how much, or the event would stay behind. */
  const scorre = (y: number) => {
    const b = box.current;
    if (!b) return 0;
    const r = b.getBoundingClientRect();
    if (y > r.bottom - 36) b.scrollTop += 14;
    else if (y < r.top + 70) b.scrollTop -= 14;
    return b.scrollTop;
  };
  const inMinuti = (dy: number, scorso: number) => Math.round((((daSchermo(dy) + scorso) / ALTEZZA_ORA) * 60) / 15) * 15;
  const sposta = (p: ReactPointerEvent, e: CalendarEvent, da: string) => {
    const prima = box.current?.scrollTop ?? 0;
    onAfferra(p, e, (_dx, dy, x, y) => {
      const scorso = scorre(y) - prima;
      const a = giornoSotto(x, y) ?? da;
      return spostato(e, Math.round((dataDi(a).getTime() - dataDi(da).getTime()) / 86_400_000), inMinuti(dy, scorso));
    });
  };
  const allunga = (p: ReactPointerEvent, e: CalendarEvent) => {
    p.stopPropagation();
    const prima = box.current?.scrollTop ?? 0;
    onAfferra(p, e, (_dx, dy, _x, y) => allungato(e, inMinuti(dy, scorre(y) - prima)));
  };
  return (
    <div className="settimana" ref={box}>
      <div className="sett-testa">
        <span />
        {giorni.map((g) => (
          <div key={g} data-giorno={g} className={g === scelto ? 'scelta' : ''}>
            <button className={`sett-giorno ${g === oggi ? 'oggi' : ''}`} aria-pressed={g === scelto} onClick={() => onGiorno(g)}>{nomeGiorno(g, { weekday: 'short', day: 'numeric' })}</button>
            {eventiDelGiorno(lista, g).filter((e) => e.allDay).map((e) => (
              <button key={chiaveEvento(e)} onPointerDown={(p) => onAfferraGiorno(p, e, g)} className="pillola piena" style={tinta(colore(e))} title={e.title} onClick={() => onApri(e)}>{e.title || tr`(senza titolo)`}</button>
            ))}
          </div>
        ))}
      </div>
      <div className="sett-ore" style={{ height: 24 * ALTEZZA_ORA }}>
        <div className="ore">{Array.from({ length: 23 }, (_, i) => <span key={i} style={{ top: (i + 1) * ALTEZZA_ORA }}>{i + 1}:00</span>)}</div>
        {giorni.map((g) => (
          <div key={g} data-giorno={g} className="colonna" onDoubleClick={(e) => e.target === e.currentTarget && onNuovo(g, Math.floor(daSchermo(e.clientY - e.currentTarget.getBoundingClientRect().top) / ALTEZZA_ORA))}>
            {posti(lista, g).map((p) => (
              <button
                key={chiaveEvento(p.evento)}
                onPointerDown={(x) => sposta(x, p.evento, g)}
                className={`blocco ${p.evento.tentative ? 'forse' : ''}`}
                style={{ ...tinta(colore(p.evento)), top: (p.da / 60) * ALTEZZA_ORA, height: ((p.a - p.da) / 60) * ALTEZZA_ORA - 2, left: `${(p.colonna / p.colonne) * 100}%`, width: `calc(${100 / p.colonne}% - 3px)` }}
                title={`${quando(p.evento)} ${p.evento.title}`}
                onClick={() => onApri(p.evento)}
              >
                <b>{p.evento.title || tr`(senza titolo)`}</b> {ora(p.evento.start)}
                {p.evento.editable && giornoDi(new Date(new Date(p.evento.end).getTime() - 1)) === g && <span className="maniglia" onPointerDown={(x) => allunga(x, p.evento)} />}
              </button>
            ))}
            {g === oggi && <div className="adesso" style={{ top: ((adesso.getHours() * 60 + adesso.getMinutes()) / 60) * ALTEZZA_ORA }} />}
          </div>
        ))}
      </div>
    </div>
  );
}
