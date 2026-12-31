import { useQuery, useQueryClient } from '@tanstack/react-query';
import type { MessageRef } from '../../../../shared/types';
import { usualCalendar, writable } from '../calendar';
import { suggestedForm } from '../eventForm';
import { api } from '../../core/api';
import { useCalendars, useMe } from '../../core/hooks';
import { tr } from '../../core/language';
import { refKey } from '../../core/util';
import { EventDialog } from './EventDialog';

/** The form filled in with what a message says. */
export function EventFromMessage({ msgRef, onClose }: { msgRef: MessageRef; onClose: (said?: string) => void }) {
  const qc = useQueryClient();
  const calendars = writable(useCalendars(true).data);
  const usualAlerts = useMe().data?.preferences.calendarAlerts;
  const seen = useQuery({
    queryKey: ['message-event', refKey(msgRef)],
    queryFn: () => api.messageEvent(msgRef),
    staleTime: Infinity,
    retry: false,
  });
  if (!seen.isSuccess || !calendars.length) {
    return (
      <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
        <div className="dialog evento" role="dialog" aria-modal="true" aria-label={tr`Nuovo evento`}>
          <div className="dialog-body">
            {seen.error ? (
              <div className="error-text" role="alert">
                {(seen.error as Error).message}
              </div>
            ) : (
              <div className="row">
                <div className="spinner" /> {tr`Cerco giorno e ora nel messaggio…`}
              </div>
            )}
          </div>
          <div className="dialog-foot">
            <span className="grow" />
            <button className="btn ghost" onClick={() => onClose()}>{tr`Chiudi`}</button>
          </div>
        </div>
      </div>
    );
  }
  return (
    <EventDialog
      event={null}
      initial={suggestedForm(seen.data, usualCalendar(calendars)!.id, new Date(), usualAlerts)}
      calendars={calendars}
      onClose={() => onClose()}
      onDone={(text) => {
        void qc.invalidateQueries({ queryKey: ['events'] });
        onClose(text);
      }}
    />
  );
}
