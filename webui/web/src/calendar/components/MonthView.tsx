import type { PointerEvent as ReactPointerEvent } from 'react';
import type { CalendarEvent } from '../../../../shared/types';
import { chiaveEvento, eventiDelGiorno, nomeGiorno, ora, quando } from '../calendar';
import { tr } from '../../core/language';
import { tinta } from './EventRow';

export interface ViewProps {
  giorni: string[];
  /** The chosen day. */
  giorno: string;
  oggi: string;
  lista: CalendarEvent[];
  colore: (e: CalendarEvent) => string | undefined;
  onGiorno: (g: string) => void;
  onNuovo: (g: string, alle?: number) => void;
  onApri: (e: CalendarEvent) => void;
  onAfferraGiorno: (p: ReactPointerEvent, e: CalendarEvent, da: string) => void;
}

export function Mese({ giorni, giorno, oggi, lista, colore, onGiorno, onNuovo, onApri, onAfferraGiorno }: ViewProps) {
  return (
    <div className="mese" style={{ gridTemplateRows: `auto repeat(${giorni.length / 7}, minmax(0, 1fr))` }}>
      {giorni.slice(0, 7).map((g) => <div key={g} className="mese-nome">{nomeGiorno(g, { weekday: 'short' })}</div>)}
      {giorni.map((g) => {
        const l = eventiDelGiorno(lista, g);
        const mostrati = l.length > 4 ? l.slice(0, 3) : l;
        return (
          <div key={g} data-giorno={g} className={`casella ${g.slice(0, 7) === giorno.slice(0, 7) ? '' : 'fuori'} ${g === giorno ? 'scelta' : ''}`} onClick={() => onGiorno(g)} onDoubleClick={() => onNuovo(g)}>
            <button className={`numero ${g === oggi ? 'oggi' : ''}`} aria-label={`${nomeGiorno(g)}, ${l.length === 1 ? tr`1 evento` : tr`${l.length} eventi`}`} aria-pressed={g === giorno}>{Number(g.slice(8))}</button>
            <div className="casella-eventi">
              {mostrati.map((e) => (
                <button
                  key={chiaveEvento(e)}
                  className={`pillola ${e.allDay ? 'piena' : ''} ${e.tentative ? 'forse' : ''}`}
                  style={tinta(colore(e))}
                  title={`${quando(e)} ${e.title}`}
                  onPointerDown={(p) => onAfferraGiorno(p, e, g)}
                  onClick={(x) => {
                    x.stopPropagation();
                    onApri(e);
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
  );
}
