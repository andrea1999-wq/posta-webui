import { useQueryClient } from '@tanstack/react-query';
import { useState, type PointerEvent as ReactPointerEvent } from 'react';
import type { CalendarEvent } from '../../../shared/types';
import { bersaglio, chiaveEvento, dataDi, quando } from './calendar';
import { giornoSotto, trascina, usePaginaFerma } from './drag';
import { daSpostare, spostato } from './moving';
import { api } from '../core/api';
import { conferma } from '../core/dialogs';
import { tr } from '../core/language';

type Dove = Pick<CalendarEvent, 'start' | 'end'>;
/** `calcola`: where the event goes, from how far the pointer went and where it is. */
export type Afferra = (p: ReactPointerEvent, e: CalendarEvent, calcola: (dx: number, dy: number, x: number, y: number) => Dove | null) => void;

/** Moves and stretches events with the pointer, and saves where they were let go. `lista`: with the dragged one where it is now. */
export function useDragEvents(tutti: CalendarEvent[], onToast: (text: string, error?: boolean) => void) {
  const qc = useQueryClient();
  usePaginaFerma();
  const [mosso, setMosso] = useState<(Dove & { chiave: string }) | null>(null);
  const lista = mosso ? tutti.map((e) => (chiaveEvento(e) === mosso.chiave ? { ...e, start: mosso.start, end: mosso.end } : e)) : tutti;

  /** Grabs an event. `calcola`: where it goes, from how far the pointer went. */
  const afferra: Afferra = (p, e, calcola) => {
    // While one is being saved the others wait: they still have the old version.
    const vero = tutti.find((x) => chiaveEvento(x) === chiaveEvento(e));
    if (!e.editable || mosso || !vero) return;
    let dove: Dove | null = null;
    trascina(p, {
      muovi: (dx, dy, x, y) => {
        dove = calcola(dx, dy, x, y) ?? dove;
        if (dove) setMosso({ chiave: chiaveEvento(vero), ...dove });
      },
      fine: (si) => void (si && dove && (dove.start !== vero.start || dove.end !== vero.end) ? salvaMosso(vero, dove) : setMosso(null)),
    });
  };
  const salvaMosso = async (e: CalendarEvent, dove: Dove) => {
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
  return { lista, afferra, afferraGiorno };
}
