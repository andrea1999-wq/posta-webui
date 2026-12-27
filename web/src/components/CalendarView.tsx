import { useQueryClient } from '@tanstack/react-query';
import { CalendarPlus, ChevronLeft, ChevronRight, Menu, Lock, MapPin, Plus, Repeat, Settings2, X } from 'lucide-react';
import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { conferma } from '../dialogs';
import type { CalendarEvent, CalendarSource, CalendarView as Calendario, EventRepeat } from '../../../shared/types';
import { api } from '../api';
import { bersaglio, conInizio, daModulo, eventiDelGiorno, FUSO, giorniMese, giorniSettimana, giornoDi, moduloDi, moduloNuovo, nomeGiorno, ora, piuGiorni, piuMesi, posti, quando, dataDi, type Modulo } from '../calendar';
import { useCalendars, useEvents } from '../hooks';
import { tr } from '../language';
import { daSchermo } from '../uiSize';

type Vista = 'mese' | 'settimana' | 'elenco';
const VISTE: [Vista, string][] = [['mese', tr`Mese`], ['settimana', tr`Settimana`], ['elenco', tr`Elenco`]];
const GIORNI_ELENCO = 42;
const ALTEZZA_ORA = 46;

const maiuscola = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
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

function Voce({ e, colore, onApri }: { e: CalendarEvent; colore: string | undefined; onApri: (e: CalendarEvent) => void }) {
  return (
    <button className={`voce ${e.tentative ? 'forse' : ''}`} style={tinta(colore)} onClick={() => onApri(e)}>
      <span className="voce-ora">{quando(e)}</span>
      <span className="voce-titolo">
        {e.title || tr`(senza titolo)`} {e.recurring && <Repeat size={12} aria-label={tr`Si ripete`} />} {!e.editable && <Lock size={12} aria-label={tr`Sola lettura`} />}
      </span>
      {e.location && (
        <span className="voce-dove">
          <MapPin size={12} /> {e.location}
        </span>
      )}
    </button>
  );
}

export function CalendarView({ onManage, onToast, onMenu }: { onManage: () => void; onToast: (text: string, error?: boolean) => void; onMenu: () => void }) {
  const qc = useQueryClient();
  const oggi = useOggi();
  const fonti = useCalendars(true);
  const calendari = useMemo(() => new Map((fonti.data ?? []).flatMap((f) => f.calendars.map((c) => [c.id, c] as const))), [fonti.data]);
  const [vista, setVista] = useState<Vista>(() => {
    const v = localStorage.getItem('vistaCalendario');
    return VISTE.find(([x]) => x === v)?.[0] ?? 'mese';
  });
  useEffect(() => localStorage.setItem('vistaCalendario', vista), [vista]);
  const [giorno, setGiorno] = useState(oggi);
  const [aperto, setAperto] = useState<{ evento: CalendarEvent } | { nuovo: Modulo } | null>(null);

  const giorni = useMemo(() => (vista === 'mese' ? giorniMese(giorno) : vista === 'settimana' ? giorniSettimana(giorno) : Array.from({ length: GIORNI_ELENCO }, (_, i) => piuGiorni(giorno, i))), [vista, giorno]);
  const inizio = dataDi(giorni[0]!).toISOString();
  const fine = dataDi(piuGiorni(giorni.at(-1)!, 1)).toISOString();
  const eventi = useEvents(inizio, fine, calendari.size > 0);
  const lista = calendari.size ? (eventi.data?.events ?? []) : [];
  const scrivibili = [...calendari.values()].filter((c) => c.writable);
  const colore = (e: CalendarEvent) => calendari.get(e.calendarId)?.color;

  const sposta = (n: number) => setGiorno((g) => (vista === 'mese' ? piuMesi(g, n) : piuGiorni(g, n * (vista === 'settimana' ? 7 : GIORNI_ELENCO))));
  const nuovo = (g: string, alle?: number) => {
    if (!scrivibili.length) return onToast(calendari.size ? tr`I calendari collegati si possono solo leggere.` : tr`Prima collega un calendario.`, true);
    const ultimo = localStorage.getItem('ultimoCalendario');
    const c = scrivibili.find((x) => x.id === ultimo) ?? scrivibili.find((x) => x.visible) ?? scrivibili[0]!;
    setAperto({ nuovo: moduloNuovo(g, c.id, new Date(), alle) });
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

  return (
    <main className="pane calendario">
      <div className="cal-testa">
        <button className="icon-btn mobile-only" title={tr`Account e cartelle`} aria-label={tr`Account e cartelle`} onClick={onMenu}><Menu size={25} /></button>
        <h1>{maiuscola(titolo)}</h1>
        {eventi.isFetching && <div className="spinner" />}
        <button className="btn" onClick={() => setGiorno(oggi)}>{tr`Oggi`}</button>
        <button className="icon-btn" title={tr`Indietro`} onClick={() => sposta(-1)}><ChevronLeft size={19} /></button>
        <button className="icon-btn" title={tr`Avanti`} onClick={() => sposta(1)}><ChevronRight size={19} /></button>
        <div className="segmented cal-viste">
          {VISTE.map(([v, nome]) => (
            <button key={v} className={vista === v ? 'on' : ''} aria-pressed={vista === v} onClick={() => setVista(v)}>{nome}</button>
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
      ) : (
        <div className={`cal-corpo ${vista === 'elenco' ? 'solo-elenco' : ''}`}>
          {vista === 'mese' && (
            <div className="mese" style={{ gridTemplateRows: `auto repeat(${giorni.length / 7}, minmax(0, 1fr))` }}>
              {giorni.slice(0, 7).map((g) => <div key={g} className="mese-nome">{nomeGiorno(g, { weekday: 'short' })}</div>)}
              {giorni.map((g) => {
                const l = eventiDelGiorno(lista, g);
                const mostrati = l.length > 4 ? l.slice(0, 3) : l;
                return (
                  <div key={g} className={`casella ${g.slice(0, 7) === giorno.slice(0, 7) ? '' : 'fuori'} ${g === giorno ? 'scelta' : ''}`} onClick={() => setGiorno(g)} onDoubleClick={() => nuovo(g)}>
                    <button className={`numero ${g === oggi ? 'oggi' : ''}`} aria-label={`${nomeGiorno(g)}, ${l.length === 1 ? tr`1 evento` : tr`${l.length} eventi`}`} aria-pressed={g === giorno}>{Number(g.slice(8))}</button>
                    <div className="casella-eventi">
                      {mostrati.map((e) => (
                        <button
                          key={`${e.calendarId}${e.href}${e.start}`}
                          className={`pillola ${e.allDay ? 'piena' : ''} ${e.tentative ? 'forse' : ''}`}
                          style={tinta(colore(e))}
                          title={`${quando(e)} ${e.title}`}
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
          {vista === 'settimana' && <Settimana giorni={giorni} oggi={oggi} scelto={giorno} lista={lista} colore={colore} onGiorno={setGiorno} onNuovo={nuovo} onApri={(evento) => setAperto({ evento })} />}
          {vista === 'elenco' && (
            <div className="elenco">
              {giorni.map((g) => {
                const l = eventiDelGiorno(lista, g);
                return l.length ? (
                  <section key={g}>
                    <h2 className={g === oggi ? 'oggi' : ''}>{g === oggi ? tr`Oggi, ${nomeGiorno(g)}` : maiuscola(nomeGiorno(g))}</h2>
                    {l.map((e) => <Voce key={`${e.calendarId}${e.href}${e.start}`} e={e} colore={colore(e)} onApri={(evento) => setAperto({ evento })} />)}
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
                {delGiorno.map((e) => <Voce key={`${e.calendarId}${e.href}${e.start}`} e={e} colore={colore(e)} onApri={(evento) => setAperto({ evento })} />)}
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
        <FinestraEvento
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

function Settimana({ giorni, oggi, scelto, lista, colore, onGiorno, onNuovo, onApri }: { giorni: string[]; oggi: string; scelto: string; lista: CalendarEvent[]; colore: (e: CalendarEvent) => string | undefined; onGiorno: (g: string) => void; onNuovo: (g: string, alle?: number) => void; onApri: (e: CalendarEvent) => void }) {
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
  return (
    <div className="settimana" ref={box}>
      <div className="sett-testa">
        <span />
        {giorni.map((g) => (
          <div key={g} className={g === scelto ? 'scelta' : ''}>
            <button className={`sett-giorno ${g === oggi ? 'oggi' : ''}`} aria-pressed={g === scelto} onClick={() => onGiorno(g)}>{nomeGiorno(g, { weekday: 'short', day: 'numeric' })}</button>
            {eventiDelGiorno(lista, g).filter((e) => e.allDay).map((e) => (
              <button key={e.calendarId + e.href + e.start} className="pillola piena" style={tinta(colore(e))} title={e.title} onClick={() => onApri(e)}>{e.title || tr`(senza titolo)`}</button>
            ))}
          </div>
        ))}
      </div>
      <div className="sett-ore" style={{ height: 24 * ALTEZZA_ORA }}>
        <div className="ore">{Array.from({ length: 23 }, (_, i) => <span key={i} style={{ top: (i + 1) * ALTEZZA_ORA }}>{i + 1}:00</span>)}</div>
        {giorni.map((g) => (
          <div key={g} className="colonna" onDoubleClick={(e) => e.target === e.currentTarget && onNuovo(g, Math.floor(daSchermo(e.clientY - e.currentTarget.getBoundingClientRect().top) / ALTEZZA_ORA))}>
            {posti(lista, g).map((p) => (
              <button
                key={p.evento.calendarId + p.evento.href + p.evento.start}
                className={`blocco ${p.evento.tentative ? 'forse' : ''}`}
                style={{ ...tinta(colore(p.evento)), top: (p.da / 60) * ALTEZZA_ORA, height: ((p.a - p.da) / 60) * ALTEZZA_ORA - 2, left: `${(p.colonna / p.colonne) * 100}%`, width: `calc(${100 / p.colonne}% - 3px)` }}
                title={`${quando(p.evento)} ${p.evento.title}`}
                onClick={() => onApri(p.evento)}
              >
                <b>{p.evento.title || tr`(senza titolo)`}</b> {ora(p.evento.start)}
              </button>
            ))}
            {g === oggi && <div className="adesso" style={{ top: ((adesso.getHours() * 60 + adesso.getMinutes()) / 60) * ALTEZZA_ORA }} />}
          </div>
        ))}
      </div>
    </div>
  );
}

const RIPETI: [EventRepeat, string][] = [['daily', tr`Ogni giorno`], ['weekly', tr`Ogni settimana`], ['monthly', tr`Ogni mese`], ['yearly', tr`Ogni anno`]];

function FinestraEvento({ evento, iniziale, calendari, onClose, onFatto }: { evento: CalendarEvent | null; iniziale: Modulo; calendari: Calendario[]; onClose: () => void; onFatto: (testo: string, giorno?: string) => void }) {
  const [m, setM] = useState(iniziale);
  const [busy, setBusy] = useState(false);
  const [errore, setErrore] = useState('');
  const [chiede, setChiede] = useState(false);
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
              {evento.location && <div><span className="label">{tr`Luogo`}</span>{evento.location}</div>}
              {evento.description && <div><span className="label">{tr`Note`}</span><div className="evento-note">{evento.description}</div></div>}
              <div className="hint">{tr`${calendari[0]?.name}: questo calendario si può solo leggere.`}</div>
            </>
          ) : (
            <>
              {daSerie && <div className="banner">{tr`Fa parte di una serie: le modifiche valgono per tutte le volte.`}</div>}
              {evento?.recurrenceId && <div className="banner">{tr`È una volta cambiata a mano: le modifiche valgono solo per questa.`}</div>}
              {!!evento?.attendees.length && <div className="banner">{tr`Ci sono invitati: Posta non li avvisa dei cambiamenti. Il servizio del calendario potrebbe farlo da solo.`}</div>}
              <input className="input grande" aria-label={tr`Titolo`} placeholder={tr`Titolo`} autoFocus={!evento} maxLength={500} value={m.title} onChange={(e) => cambia({ title: e.target.value })} />
              <label className="check"><input type="checkbox" checked={m.allDay} onChange={(e) => cambia({ allDay: e.target.checked })} /> {tr`Tutto il giorno`}</label>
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
              <div>
                <label className="label">{tr`Note`}</label>
                <textarea className="input area" rows={4} value={m.description} onChange={(e) => cambia({ description: e.target.value })} />
              </div>
            </>
          )}
          {!!evento?.attendees.length && (
            <div>
              <span className="label">{tr`Invitati`}</span>
              <div className="evento-note">{evento.attendees.join(', ')}</div>
              {evento.organizer && <div className="hint">{tr`Organizza ${evento.organizer}`}</div>}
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
