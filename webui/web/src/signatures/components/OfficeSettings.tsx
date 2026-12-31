import { ArrowDown, ArrowLeft, ArrowUp, Building2, MousePointerClick, Pencil, Plus, Trash2, Users } from 'lucide-react';
import { useState } from 'react';
import type { OfficeSignature } from '../../../../shared/types';
import { confirm } from '../../core/dialogs';
import { tr } from '../../core/language';
import { FRESH, summary, useOffice, useOfficeChanges } from '../office';
import { OfficeClicksPage } from './OfficeClicks';
import { OfficeEditor } from './OfficeEditor';
import { OfficePeopleList } from './OfficePeople';
import { Preview } from './SignatureSettings';

/** Signatures for everybody: only for whoever manages the server. It opens in place of one's own signatures. */
export function OfficeSettings({ onBack }: { onBack: () => void }) {
  const office = useOffice();
  const changes = useOfficeChanges();
  const [open, setOpen] = useState<string | null>(null);
  const [page, setPage] = useState<'signatures' | 'people' | 'clicks'>('signatures');
  const [error, setError] = useState('');
  if (office.error) return <div className="error-text">{office.error.message}</div>;
  if (!office.data) return <div className="hint">{tr`Carico le firme…`}</div>;
  const { signatures, people } = office.data;
  const editing = open === 'new' ? FRESH : signatures.find((s) => s.id === open);
  if (editing) return <OfficeEditor key={open} signature={editing} people={people} onBack={() => setOpen(null)} />;

  const run = async (what: () => Promise<unknown>) => {
    setError('');
    try {
      await what();
    } catch (err) {
      setError((err as Error).message);
    }
  };
  const move = (i: number, by: number) => {
    const l = [...signatures];
    l.splice(i + by, 0, ...l.splice(i, 1));
    void run(() => changes.order(l));
  };
  return (
    <>
      <div className="signature-head">
        <button type="button" className="icon-btn" title={tr`Torna alle firme`} onClick={onBack}>
          <ArrowLeft size={18} />
        </button>
        <span className="grow">
          <b>{tr`Firme per tutti`}</b>
        </span>
      </div>
      <div className="segmented wide" role="group" aria-label={tr`Firme per tutti`}>
        <button
          type="button"
          className={page === 'signatures' ? 'on' : ''}
          aria-pressed={page === 'signatures'}
          onClick={() => setPage('signatures')}
        >
          <Building2 size={15} /> {tr`Firme`}
        </button>
        <button
          type="button"
          className={page === 'people' ? 'on' : ''}
          aria-pressed={page === 'people'}
          onClick={() => setPage('people')}
        >
          <Users size={15} /> {tr`Persone`}
        </button>
        <button
          type="button"
          className={page === 'clicks' ? 'on' : ''}
          aria-pressed={page === 'clicks'}
          onClick={() => setPage('clicks')}
        >
          <MousePointerClick size={15} /> {tr`Clic`}
        </button>
      </div>
      {page === 'people' ? (
        <OfficePeopleList people={people} />
      ) : page === 'clicks' ? (
        <OfficeClicksPage />
      ) : (
        <div>
          <div className="hint">{tr`Le mette il server quando un messaggio parte: valgono dal sito, dalle app e dagli assistenti, e chi scrive non le può dimenticare. Non valgono per chi spedisce con altri programmi, come Outlook.`}</div>
          {signatures.length > 0 && (
            <ul className="signature-list office-list">
              {signatures.map((s, i) => (
                <li key={s.id} className={s.on ? '' : 'off'}>
                  <div className="signature-head">
                    <label className="check">
                      <input
                        type="checkbox"
                        checked={s.on}
                        aria-label={tr`Attiva “${s.name}”`}
                        onChange={(e) => void run(() => changes.change({ ...s, on: e.target.checked }))}
                      />
                    </label>
                    <span className="grow">
                      <b>{s.name}</b>
                      <span className="sub">{summary(s)}</span>
                    </span>
                    <button
                      type="button"
                      className="icon-btn"
                      title={tr`Sposta su`}
                      disabled={i === 0}
                      onClick={() => move(i, -1)}
                    >
                      <ArrowUp size={16} />
                    </button>
                    <button
                      type="button"
                      className="icon-btn"
                      title={tr`Sposta giù`}
                      disabled={i === signatures.length - 1}
                      onClick={() => move(i, 1)}
                    >
                      <ArrowDown size={16} />
                    </button>
                    <button type="button" className="icon-btn" title={tr`Modifica`} onClick={() => setOpen(s.id)}>
                      <Pencil size={16} />
                    </button>
                    <button type="button" className="icon-btn" title={tr`Elimina`} onClick={() => void remove(s)}>
                      <Trash2 size={16} />
                    </button>
                  </div>
                  <Preview html={s.html} />
                </li>
              ))}
            </ul>
          )}
          <button type="button" className="btn primary" onClick={() => setOpen('new')}>
            <Plus size={16} /> {tr`Nuova firma per tutti`}
          </button>
          <div className="hint">{tr`Se più firme prendono il posto di quella personale, vale la prima dell’elenco che va bene. Quelle da mettere sotto si aggiungono tutte.`}</div>
        </div>
      )}
      {error && (
        <div role="alert" className="error-text">
          {error}
        </div>
      )}
    </>
  );

  async function remove(s: OfficeSignature) {
    if (await confirm(tr`Eliminare “${s.name}”?`, tr`Elimina`, { danger: true })) await run(() => changes.remove(s.id));
  }
}
