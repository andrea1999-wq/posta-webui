import { useQuery, useQueryClient } from '@tanstack/react-query';
import type { MessageRef } from '../../../../shared/types';
import { calendarioSolito, scrivibili } from '../calendar';
import { moduloProposto } from '../eventForm';
import { api } from '../../core/api';
import { useCalendars, useMe } from '../../core/hooks';
import { tr } from '../../core/language';
import { refKey } from '../../core/util';
import { EventDialog } from './EventDialog';

/** The form filled in with what a message says. */
export function EventFromMessage({ msgRef, onClose }: { msgRef: MessageRef; onClose: (detto?: string) => void }) {
  const qc = useQueryClient();
  const calendari = scrivibili(useCalendars(true).data);
  const soliti = useMe().data?.preferences.calendarAlerts;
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
  return (
    <EventDialog
      evento={null}
      iniziale={moduloProposto(letto.data, calendarioSolito(calendari)!.id, new Date(), soliti)}
      calendari={calendari}
      onClose={() => onClose()}
      onFatto={(testo) => {
        void qc.invalidateQueries({ queryKey: ['events'] });
        onClose(testo);
      }}
    />
  );
}
