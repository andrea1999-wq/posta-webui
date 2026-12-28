import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Eye, EyeOff, X } from 'lucide-react';
import { useState } from 'react';
import type { AccountView, TrackedMessage } from '../../../shared/types';
import { api } from '../api';
import { conferma } from '../dialogs';
import { num, tr } from '../language';
import { aperture } from '../openings';
import { formatFullDate, formatListDate } from '../util';

export type Quali = 'tutte' | 'aperte' | 'chiuse';
export const scegliTracciate = (l: TrackedMessage[], quali: Quali): TrackedMessage[] => (quali === 'tutte' ? l : l.filter((m) => m.reads.opens > 0 === (quali === 'aperte')));

const esito = (m: TrackedMessage) => (m.reads.opens ? tr`Probabilmente letta` : Date.parse(m.sentAt) > Date.now() ? tr`Deve partire` : m.reads.auto ? tr`Scaricata in automatico, forse non letta` : tr`Non risulta aperta`);

/** The messages sent asking to know whether they get opened, and what is known. */
export function OpeningsDialog({ accounts, onShow, onClose }: { accounts: Map<string, AccountView>; onShow: (m: TrackedMessage) => void; onClose: () => void }) {
  const q = useQuery({ queryKey: ['tracked'], queryFn: api.tracked, refetchOnMount: 'always' });
  const qc = useQueryClient();
  const [quali, setQuali] = useState<Quali>('tutte');
  const [error, setError] = useState<string | null>(null);
  const dimentica = async (m: TrackedMessage) => {
    if (!(await conferma(tr`Togliere dall'elenco?`, tr`Togli`, { testo: tr`Posta non saprà più se questa mail viene aperta. La mail resta dov'è.` }))) return;
    setError(null);
    try {
      await api.forgetTracked(m);
      qc.setQueryData<{ messages: TrackedMessage[] }>(['tracked'], (d) => d && { messages: d.messages.filter((x) => x.accountId !== m.accountId || x.messageId !== m.messageId) });
    } catch (err) {
      setError((err as Error).message);
    }
  };
  const tutte = q.data?.messages ?? [];
  const l = scegliTracciate(tutte, quali);
  const VOCI: [Quali, string][] = [['tutte', tr`Tutte`], ['aperte', tr`Aperte`], ['chiuse', tr`Non aperte`]];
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
            {VOCI.map(([k, nome]) => (
              <button key={k} className={quali === k ? 'on' : ''} aria-pressed={quali === k} onClick={() => setQuali(k)}>
                {nome} {q.data && num(scegliTracciate(tutte, k).length)}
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
          {q.data && !l.length && <div className="muted">{tutte.length ? tr`Nessuna mail qui.` : tr`Nessuna mail inviata con il pixel. Per usarlo tocca l'icona dell'occhio mentre scrivi.`}</div>}
          {l.map((m) => {
            const casella = accounts.get(m.accountId);
            const aperta = m.reads.opens > 0;
            return (
              <div className="iscrizione" key={`${m.accountId} ${m.messageId}`}>
                <button className="iscrizione-chi" onClick={() => onShow(m)} disabled={m.subject === null} title={m.subject === null ? undefined : tr`Apri negli inviati`}>
                  <span className={`apertura ${aperta ? 'si' : ''}`}>{aperta ? <Eye size={18} /> : <EyeOff size={18} />}</span>
                  <span className="grow">
                    <span className="outbox-subject">{m.subject === null ? tr`(non è più negli inviati)` : m.subject || tr`(senza oggetto)`}</span>
                    <span className="sub">
                      {m.to.length > 0 && `${tr`A: ${m.to.map((a) => a.name || a.address).join(', ')}`} · `}
                      <span className="inline" title={formatFullDate(m.sentAt)}>{formatListDate(m.sentAt)}</span>
                      {accounts.size > 1 && casella && (
                        <>
                          {' · '}
                          <span className="dot" style={{ background: casella.color }} /> {casella.name}
                        </>
                      )}
                    </span>
                    {(aperta || m.reads.auto) && <span className="sub apertura-quando">{aperture(m.reads, m.to.length > 1)}</span>}
                  </span>
                </button>
                <span className={`apertura-esito ${aperta ? 'si' : ''}`}>{esito(m)}</span>
                <button type="button" className="icon-btn" title={tr`Togli dall'elenco`} aria-label={tr`Togli dall'elenco`} onClick={() => void dimentica(m)}>
                  <X size={15} />
                </button>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
