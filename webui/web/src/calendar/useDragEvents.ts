import { useQueryClient } from '@tanstack/react-query';
import { useState, type PointerEvent as ReactPointerEvent } from 'react';
import type { CalendarEvent } from '../../../shared/types';
import { targetEvent, eventKey, dateOf, when } from './calendar';
import { dayUnder, drag, useStillPage } from './drag';
import { toMove, relocated } from './moving';
import { api } from '../core/api';
import { confirm } from '../core/dialogs';
import { tr } from '../core/language';

type WhereTo = Pick<CalendarEvent, 'start' | 'end'>;
/** `compute`: where the event goes, from how far the pointer went and where it is. */
export type Grab = (
  p: ReactPointerEvent,
  e: CalendarEvent,
  compute: (dx: number, dy: number, x: number, y: number) => WhereTo | null,
) => void;

/** Moves and stretches events with the pointer, and saves where they were let go. `list`: with the dragged one where it is now. */
export function useDragEvents(all: CalendarEvent[], onToast: (text: string, error?: boolean) => void) {
  const qc = useQueryClient();
  useStillPage();
  const [moved, setMoved] = useState<(WhereTo & { key: string }) | null>(null);
  const list = moved
    ? all.map((e) => (eventKey(e) === moved.key ? { ...e, start: moved.start, end: moved.end } : e))
    : all;

  /** Grabs an event. `compute`: where it goes, from how far the pointer went. */
  const grab: Grab = (p, e, compute) => {
    // While one is being saved the others wait: they still have the old version.
    const real = all.find((x) => eventKey(x) === eventKey(e));
    if (!e.editable || moved || !real) return;
    let where: WhereTo | null = null;
    drag(p, {
      onDrag: (dx, dy, x, y) => {
        where = compute(dx, dy, x, y) ?? where;
        if (where) setMoved({ key: eventKey(real), ...where });
      },
      end: (yes) =>
        void (yes && where && (where.start !== real.start || where.end !== real.end)
          ? saveMoved(real, where)
          : setMoved(null)),
    });
  };
  const saveMoved = async (e: CalendarEvent, where: WhereTo) => {
    try {
      const wholeSeries = e.recurring && !e.recurrenceId;
      const text = [
        wholeSeries && tr`Fa parte di una serie: si spostano tutte le volte.`,
        e.guests.length > 0 && tr`Gli invitati ricevono un avviso.`,
      ]
        .filter(Boolean)
        .join(' ');
      if (text && !(await confirm(tr`Spostare “${e.title || tr`(senza titolo)`}”?`, tr`Sposta`, { text }))) return;
      await api.updateEvent(targetEvent(e), toMove(e, where));
      await qc.invalidateQueries({ queryKey: ['events'] });
      onToast(tr`Spostato: ${when({ ...e, ...where })}`);
    } catch (err) {
      onToast((err as Error).message, true);
      void qc.invalidateQueries({ queryKey: ['events'] });
    } finally {
      setMoved(null);
    }
  };
  /** By whole days, from the box where it was grabbed to the one under the pointer. */
  const grabDay = (p: ReactPointerEvent, e: CalendarEvent, from: string) =>
    grab(p, e, (_dx, _dy, x, y) => {
      const a = dayUnder(x, y);
      return a ? relocated(e, Math.round((dateOf(a).getTime() - dateOf(from).getTime()) / 86_400_000)) : null;
    });
  return { list, grab, grabDay };
}
