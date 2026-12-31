import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Eye, EyeOff, Trash2, X } from 'lucide-react';
import { useState } from 'react';
import type { AccountView, TrackedMessage } from '../../../../shared/types';
import { api } from '../../core/api';
import { confirm } from '../../core/dialogs';
import { num, tr } from '../../core/language';
import { openingsText } from '../openings';
import { formatFullDate, formatListDate } from '../../core/util';

export type OpeningFilter = 'tutte' | 'aperte' | 'chiuse';
export const chooseTracked = (l: TrackedMessage[], filter: OpeningFilter): TrackedMessage[] =>
  filter === 'tutte' ? l : l.filter((m) => m.reads.opens > 0 === (filter === 'aperte'));

const outcome = (m: TrackedMessage) =>
  m.reads.opens
    ? tr`Probabilmente letta`
    : Date.parse(m.sentAt) > Date.now()
      ? tr`Deve partire`
      : m.reads.auto
        ? tr`Scaricata in automatico, forse non letta`
        : tr`Non risulta aperta`;

/** The messages sent asking to know whether they get opened, and what is known. */
export function OpeningsDialog({
  accounts,
  onShow,
  onClose,
}: {
  accounts: Map<string, AccountView>;
  onShow: (m: TrackedMessage) => void;
  onClose: () => void;
}) {
  const q = useQuery({ queryKey: ['tracked'], queryFn: api.tracked, refetchOnMount: 'always' });
  const [filter, setFilter] = useState<OpeningFilter>('tutte');
  const qc = useQueryClient();
  const [error, setError] = useState('');
  const remove = async (m: TrackedMessage) => {
    if (
      !(await confirm(tr`Non seguire più questa mail?`, tr`Togli dalla lista`, {
        text: tr`Non saprai più se viene aperta. La mail resta negli inviati.`,
      }))
    )
      return;
    try {
      await api.forgetTracked(m);
      setError('');
      qc.setQueryData<{ messages: TrackedMessage[] }>(
        ['tracked'],
        (d) => d && { messages: d.messages.filter((x) => x.accountId !== m.accountId || x.messageId !== m.messageId) },
      );
      // Its message says so too.
      void qc.invalidateQueries({ queryKey: ['message'] });
    } catch (err) {
      setError((err as Error).message);
    }
  };
  const all = q.data?.messages ?? [];
  const l = chooseTracked(all, filter);
  const ITEMS: [OpeningFilter, string][] = [
    ['tutte', tr`Tutte`],
    ['aperte', tr`Aperte`],
    ['chiuse', tr`Non aperte`],
  ];
  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog iscrizioni" role="dialog" aria-modal="true" aria-label={tr`Pixel di lettura`}>
        <div className="dialog-head">
          <h2>{tr`Pixel di lettura`}</h2>
          <button className="icon-btn" onClick={onClose} title={tr`Chiudi`}>
            <X size={17} />
          </button>
        </div>
        <div className="iscrizioni-filtri">
          <div className="tabs">
            {ITEMS.map(([k, name]) => (
              <button
                key={k}
                className={filter === k ? 'on' : ''}
                aria-pressed={filter === k}
                onClick={() => setFilter(k)}
              >
                {name} {q.data && num(chooseTracked(all, k).length)}
              </button>
            ))}
          </div>
        </div>
        <div className="dialog-body">
          <div className="muted hint">{tr`Le mail che hai inviato chiedendo di sapere se vengono aperte. È un’indicazione, non una prova: chi blocca le immagini non risulta, e certi programmi le scaricano da soli.`}</div>
          {q.isLoading && (
            <div className="iscrizioni-stato" role="status">
              <div className="spinner" /> {tr`Carico…`}
            </div>
          )}
          {q.error && <div className="error-text">{(q.error as Error).message}</div>}
          {error && <div className="error-text">{error}</div>}
          {q.data && !l.length && (
            <div className="muted">
              {all.length
                ? tr`Nessuna mail qui.`
                : tr`Nessuna mail inviata con il pixel. Quando ne mandi una, Posta ti chiede se vuoi sapere quando viene aperta.`}
            </div>
          )}
          {l.map((m) => {
            const mailbox = accounts.get(m.accountId);
            const opened = m.reads.opens > 0;
            return (
              <div className="iscrizione" key={`${m.accountId} ${m.messageId}`}>
                <button
                  className="iscrizione-chi"
                  onClick={() => onShow(m)}
                  disabled={m.subject === null}
                  title={m.subject === null ? undefined : tr`Apri negli inviati`}
                >
                  <span className={`apertura ${opened ? 'si' : ''}`}>
                    {opened ? <Eye size={18} /> : <EyeOff size={18} />}
                  </span>
                  <span className="grow">
                    <span className="outbox-subject">
                      {m.subject === null ? tr`(non è più negli inviati)` : m.subject || tr`(senza oggetto)`}
                    </span>
                    <span className="sub">
                      {m.to.length > 0 && `${tr`A: ${m.to.map((a) => a.name || a.address).join(', ')}`} · `}
                      <span className="inline" title={formatFullDate(m.sentAt)}>
                        {formatListDate(m.sentAt)}
                      </span>
                      {accounts.size > 1 && mailbox && (
                        <>
                          {' · '}
                          <span className="dot" style={{ background: mailbox.color }} /> {mailbox.name}
                        </>
                      )}
                    </span>
                    {(opened || m.reads.auto) && (
                      <span className="sub apertura-quando">{openingsText(m.reads, m.to.length > 1)}</span>
                    )}
                  </span>
                </button>
                <span className={`apertura-esito ${opened ? 'si' : ''}`}>{outcome(m)}</span>
                <button
                  className="icon-btn"
                  onClick={() => void remove(m)}
                  title={tr`Togli dalla lista`}
                  aria-label={tr`Togli dalla lista`}
                >
                  <Trash2 size={16} />
                </button>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
