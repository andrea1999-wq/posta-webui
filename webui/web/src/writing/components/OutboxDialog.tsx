import { Clock, Pencil, RotateCw, Send, Trash2, X } from 'lucide-react';
import { useState } from 'react';
import type { AccountView, OutboxItem } from '../../../../shared/types';
import { formatSnoozeTime } from '../../list/snooze';
import { displayName } from '../../core/util';
import { tr } from '../../core/language';

interface Props {
  items: OutboxItem[];
  accounts: Map<string, AccountView>;
  onEdit: (item: OutboxItem) => Promise<void>;
  onSendNow: (item: OutboxItem) => Promise<void>;
  onDiscard: (item: OutboxItem) => Promise<void>;
  onClose: () => void;
}

/** Outbox: scheduled, waiting or not sent. */
export function OutboxDialog({ items, accounts, onEdit, onSendNow, onDiscard, onClose }: Props) {
  const [busy, setBusy] = useState<string | null>(null);
  const run = async (item: OutboxItem, fn: (i: OutboxItem) => Promise<void>) => {
    setBusy(item.id);
    try {
      await fn(item);
    } finally {
      setBusy(null);
    }
  };
  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog" role="dialog" aria-modal="true">
        <div className="dialog-head">
          <h2>{tr`Posta in uscita`}</h2>
          <button className="icon-btn" onClick={onClose} title={tr`Chiudi`}>
            <X size={17} />
          </button>
        </div>
        <div className="dialog-body">
          {items.length === 0 && <div className="muted">{tr`Niente in attesa: tutto è partito.`}</div>}
          {items.map((i) => {
            const departed = i.state === 'sent' || i.state === 'saving';
            const off = busy !== null || i.state === 'sending' || i.state === 'saving';
            return (
              <div className={`outbox-item ${i.state}`} key={i.id}>
                <div className="grow">
                  <div className="outbox-subject">{i.subject || tr`(senza oggetto)`}</div>
                  <div className="sub">
                    {tr`A ${i.to.map(displayName).join(', ') || tr`(solo destinatari nascosti)`}`} ·{' '}
                    {accounts.get(i.accountId)?.name ?? tr`Casella`}
                    {i.assistant && <b> · {tr`scritto da “${i.assistant}”`}</b>}
                  </div>
                  <div className="outbox-when">
                    {i.state === 'failed' ? (
                      <span className="error-text">{i.error ?? tr`Non è partito`}</span>
                    ) : i.state === 'sending' ? (
                      tr`Sta partendo…`
                    ) : i.state === 'saving' ? (
                      tr`Partito. Salvo la copia in Inviati…`
                    ) : i.state === 'sent' ? (
                      <>
                        {tr`Partito. Manca la copia in Inviati: riprovo ${formatSnoozeTime(i.sendAt)}`}
                        {i.error && <span className="error-text"> · {i.error}</span>}
                      </>
                    ) : (
                      <>
                        <Clock size={12} />{' '}
                        {i.attempts > 0
                          ? tr`Riprovo ${formatSnoozeTime(i.sendAt)}`
                          : tr`Parte ${formatSnoozeTime(i.sendAt)}`}
                        {i.error && <span className="error-text"> · {i.error}</span>}
                      </>
                    )}
                  </div>
                </div>
                <button
                  className="icon-btn"
                  title={departed ? tr`Riprova la copia` : i.state === 'failed' ? tr`Riprova` : tr`Invia ora`}
                  disabled={off}
                  onClick={() => void run(i, onSendNow)}
                >
                  {departed || i.state === 'failed' ? <RotateCw size={16} /> : <Send size={16} />}
                </button>
                {!departed && (
                  <button
                    className="icon-btn"
                    title={tr`Ferma e modifica`}
                    disabled={off}
                    onClick={() => void run(i, onEdit)}
                  >
                    <Pencil size={16} />
                  </button>
                )}
                <button
                  className="icon-btn"
                  title={departed ? tr`Rinuncia alla copia` : tr`Elimina`}
                  disabled={off}
                  onClick={() => void run(i, onDiscard)}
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
