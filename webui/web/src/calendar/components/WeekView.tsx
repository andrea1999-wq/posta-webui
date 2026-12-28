import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';
import type { CalendarEvent } from '../../../../shared/types';
import { daSchermo } from '../../appearance/uiSize';
import { chiaveEvento, dataDi, eventiDelGiorno, giornoDi, nomeGiorno, ora, posti, quando } from '../calendar';
import { giornoSotto } from '../drag';
import { allungato, spostato } from '../moving';
import { tr } from '../../core/language';
import type { Afferra } from '../useDragEvents';
import { tinta } from './EventRow';
import type { ViewProps } from './MonthView';

/** Height of an hour, in pixels: the lines in calendar.css follow it. */
const ALTEZZA_ORA = 46;

export function Settimana({ giorni, oggi, giorno, lista, colore, onGiorno, onNuovo, onApri, onAfferra, onAfferraGiorno }: ViewProps & { onAfferra: Afferra }) {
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
          <div key={g} data-giorno={g} className={g === giorno ? 'scelta' : ''}>
            <button className={`sett-giorno ${g === oggi ? 'oggi' : ''}`} aria-pressed={g === giorno} onClick={() => onGiorno(g)}>{nomeGiorno(g, { weekday: 'short', day: 'numeric' })}</button>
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
