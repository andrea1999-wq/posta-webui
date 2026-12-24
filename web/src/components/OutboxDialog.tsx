import { Clock, Pencil, RotateCw, Send, Trash2, X } from 'lucide-react';
import { useState } from 'react';
import type { AccountView, OutboxItem } from '../../../shared/types';
import { formatSnoozeTime } from '../snooze';
import { displayName } from '../util';

interface Props {
  items: OutboxItem[];
  accounts: Map<string, AccountView>;
  onEdit: (item: OutboxItem) => Promise<void>;
  onSendNow: (item: OutboxItem) => Promise<void>;
  onDiscard: (item: OutboxItem) => Promise<void>;
  onClose: () => void;
}

/** Posta in uscita: programmata, in attesa o non partita. */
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
          <h2>Posta in uscita</h2>
          <button className="icon-btn" onClick={onClose} title="Chiudi">
            <X size={17} />
          </button>
        </div>
        <div className="dialog-body">
          {items.length === 0 && <div className="muted">Niente in attesa: tutto è partito.</div>}
          {items.map((i) => {
            const partito = i.state === 'sent' || i.state === 'saving';
            const off = busy !== null || i.state === 'sending' || i.state === 'saving';
            return (
              <div className={`outbox-item ${i.state}`} key={i.id}>
                <div className="grow">
                  <div className="outbox-subject">{i.subject || '(senza oggetto)'}</div>
                  <div className="sub">
                    A {i.to.map(displayName).join(', ') || '(solo destinatari nascosti)'} · {accounts.get(i.accountId)?.name ?? 'Casella'}
                    {i.assistant && <b> · scritto da “{i.assistant}”</b>}
                  </div>
                  <div className="outbox-when">
                    {i.state === 'failed' ? (
                      <span className="error-text">{i.error ?? 'Non è partito'}</span>
                    ) : i.state === 'sending' ? (
                      'Sta partendo…'
                    ) : i.state === 'saving' ? (
                      'Partito. Salvo la copia in Inviati…'
                    ) : i.state === 'sent' ? (
                      <>
                        Partito. Manca la copia in Inviati: riprovo {formatSnoozeTime(i.sendAt)}
                        {i.error && <span className="error-text"> · {i.error}</span>}
                      </>
                    ) : (
                      <>
                        <Clock size={12} /> {i.attempts > 0 ? 'Riprovo' : 'Parte'} {formatSnoozeTime(i.sendAt)}
                        {i.error && <span className="error-text"> · {i.error}</span>}
                      </>
                    )}
                  </div>
                </div>
                <button className="icon-btn" title={partito ? 'Riprova la copia' : i.state === 'failed' ? 'Riprova' : 'Invia ora'} disabled={off} onClick={() => void run(i, onSendNow)}>
                  {partito || i.state === 'failed' ? <RotateCw size={16} /> : <Send size={16} />}
                </button>
                {!partito && (
                  <button className="icon-btn" title="Ferma e modifica" disabled={off} onClick={() => void run(i, onEdit)}>
                    <Pencil size={16} />
                  </button>
                )}
                <button className="icon-btn" title={partito ? 'Rinuncia alla copia' : 'Elimina'} disabled={off} onClick={() => void run(i, onDiscard)}>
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
