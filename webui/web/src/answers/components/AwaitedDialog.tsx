import { useQueryClient } from '@tanstack/react-query';
import { Check, Hourglass, TriangleAlert, X } from 'lucide-react';
import { useState } from 'react';
import type { AccountView, Awaited } from '../../../../shared/types';
import { api } from '../../core/api';
import { pick } from '../../core/dialogs';
import { tr } from '../../core/language';
import { parseLocation, type Route } from '../../core/routing';
import { formatFullDate, formatListDate } from '../../core/util';
import { answerBy, DAYS, daysName, useAwaited, waitingFor } from '../waiting';

/** The messages sent that nobody has answered yet, those out of time first. */
export function AwaitedDialog({
  accounts,
  onGo,
  onClose,
}: {
  accounts: Map<string, AccountView>;
  onGo: (r: Route) => void;
  onClose: () => void;
}) {
  const { data: list, error } = useAwaited();
  const qc = useQueryClient();
  const [failed, setFailed] = useState('');
  const run = async (what: () => Promise<{ messages: Awaited[] }>) => {
    try {
      setFailed('');
      qc.setQueryData(['awaited'], await what());
    } catch (err) {
      setFailed((err as Error).message);
    }
  };
  const later = async (w: Awaited) => {
    const n = await pick(
      tr`Quanto aspettare ancora?`,
      DAYS.map((d) => ({ value: d, text: daysName(d) })),
    );
    if (n) await run(() => api.awaitUntil(w.id, answerBy(Date.now(), n)!));
  };
  const open = (w: Awaited) =>
    api.awaitedPage(w.id).then(
      ({ url }) => {
        const u = new URL(url, window.location.origin);
        onGo(parseLocation(u.pathname, u.search));
      },
      (err: Error) => setFailed(err.message),
    );
  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog iscrizioni" role="dialog" aria-modal="true" aria-label={tr`Aspetto risposta`}>
        <div className="dialog-head">
          <h2>{tr`Aspetto risposta`}</h2>
          <button className="icon-btn" onClick={onClose} title={tr`Chiudi`}>
            <X size={17} />
          </button>
        </div>
        <div className="dialog-body">
          <div className="muted hint">{tr`I messaggi spediti con la clessidra. Quando qualcuno risponde escono da soli da questo elenco; le risposte automatiche non contano.`}</div>
          {error && <div className="error-text">{error.message}</div>}
          {failed && (
            <div role="alert" className="error-text">
              {failed}
            </div>
          )}
          {list && !list.length && (
            <div className="muted">{tr`Non aspetti nessuna risposta. Per farlo tocca la clessidra mentre scrivi un messaggio.`}</div>
          )}
          {list?.map((w) => {
            const box = accounts.get(w.accountId);
            return (
              <div className="iscrizione" key={w.id}>
                <button className="iscrizione-chi" onClick={() => void open(w)} title={tr`Apri negli inviati`}>
                  <span className={w.late ? 'error-text' : ''}>
                    {w.late ? <TriangleAlert size={18} /> : <Hourglass size={18} />}
                  </span>
                  <span className="grow">
                    <span className="outbox-subject">{w.subject || tr`(senza oggetto)`}</span>
                    <span className="sub">
                      {tr`A: ${w.to.map((a) => a.name || a.address).join(', ')}`} ·{' '}
                      <span className="inline" title={formatFullDate(w.sentAt)}>
                        {formatListDate(w.sentAt)}
                      </span>
                      {accounts.size > 1 && box && (
                        <>
                          {' · '}
                          <span className="dot" style={{ background: box.color }} /> {box.name}
                        </>
                      )}
                    </span>
                    <span className="sub">{waitingFor(w)}</span>
                  </span>
                </button>
                <button className="btn" onClick={() => void later(w)}>{tr`Aspetta ancora`}</button>
                <button
                  className="icon-btn"
                  onClick={() => void run(() => api.stopAwaiting(w.id))}
                  title={tr`Non aspettare più`}
                  aria-label={tr`Non aspettare più`}
                >
                  <Check size={17} />
                </button>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
