import { useQueryClient } from '@tanstack/react-query';
import { Pencil, Plus, Trash2, X } from 'lucide-react';
import { useState } from 'react';
import { useMe } from '../../core/hooks';
import { conferma } from '../../core/dialogs';
import type { AccountDefaults, AccountInput, AccountView, OauthProvider } from '../../../../shared/types';
import { mancanti, newAccountInput, primaVista, segnaVista } from '../accountForm';
import { api } from '../../core/api';
import { PrimaConfigurazione } from '../../settings/components/ServerSignIns';
import { tr } from '../../core/language';
import { AccountForm, fromView } from './AccountForm';

export const VUOTI: AccountDefaults = { name: '', displayName: '', email: '', imap: { host: '', port: 993, tls: 'tls', user: '' }, smtp: { host: '', port: 465, tls: 'tls', user: '' }, password: false };
export function AccountsDialog({
  accounts,
  defaults,
  accessi,
  gestore,
  onConfigura,
  onClose,
  startWithNew,
}: {
  accounts: AccountView[];
  defaults: AccountDefaults;
  accessi: OauthProvider[];
  /** Manages the server: at first start sets up Google's and Microsoft's sign-ins. */
  gestore: boolean;
  onConfigura: () => void;
  onClose: () => void;
  startWithNew?: boolean;
}) {
  const qc = useQueryClient();
  const sounds = useMe().data?.preferences.accountSounds;
  const [editing, setEditing] = useState<{ id?: string; oauth?: OauthProvider | null; input: AccountInput } | null>(
    startWithNew ? { input: newAccountInput(accounts.map((a) => a.color), defaults) } : null,
  );
  const [avviso, setAvviso] = useState<string | null>(null);
  const mancano = mancanti(accessi);
  const [prima, setPrima] = useState(() => !!startWithNew && gestore && mancano.length > 0 && !primaVista());
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: ['me'] });
    void qc.invalidateQueries({ queryKey: ['accounts'] });
    void qc.invalidateQueries({ queryKey: ['folders'] });
    void qc.invalidateQueries({ queryKey: ['messages'] });
  };

  if (prima)
    return (
      <div className="overlay">
        <div className="dialog" role="dialog" aria-modal="true">
          <PrimaConfigurazione
            mancano={mancano}
            onClose={onClose}
            onContinua={() => {
              segnaVista();
              setPrima(false);
            }}
          />
        </div>
      </div>
    );
  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog" role="dialog" aria-modal="true">
        <div className="dialog-head">
          <h2>{editing ? (editing.id ? tr`Modifica casella` : tr`Nuova casella`) : tr`Caselle`}</h2>
          <button className="icon-btn" onClick={onClose} title={tr`Chiudi`}>
            <X size={17} />
          </button>
        </div>
        {editing ? (
          <AccountForm
            initial={editing.input}
            altre={accounts.filter((a) => a.id !== editing.id)}
            id={editing.id}
            sound={(editing.id && sounds?.[editing.id]) || ''}
            oauth={editing.oauth}
            accessi={accessi}
            onConfigura={gestore ? onConfigura : undefined}
            onCancel={() => (accounts.length ? setEditing(null) : onClose())}
            onDone={(a) => {
              setAvviso(a ?? null);
              refresh();
              setEditing(null);
            }}
          />
        ) : (
          <>
            <div className="dialog-body">
              {avviso && <div className="banner" role="status">{avviso}</div>}
              {accounts.length === 0 && <div className="muted">{tr`Ancora nessuna casella.`}</div>}
              {accounts.map((a) => (
                <div className="account-card" key={a.id}>
                  <span className="swatch" style={{ background: a.color, cursor: 'default' }} />
                  <div className="grow">
                    <div style={{ fontWeight: 600 }}>{a.name}</div>
                    <div className="sub">
                      {a.email} · {a.imap.host}
                    </div>
                  </div>
                  <button className="icon-btn" title={tr`Modifica`} onClick={() => setEditing({ id: a.id, oauth: a.oauth, input: fromView(a) })}>
                    <Pencil size={16} />
                  </button>
                  <button
                    className="icon-btn"
                    title={tr`Togli`}
                    onClick={async () => {
                      if (!(await conferma(tr`Togliere ${a.name}?`, tr`Togli`, { testo: tr`La posta sul server resta dov'è.`, pericolo: true }))) return;
                      setAvviso(null);
                      // With mail still in the outbox the server refuses and says what to do.
                      await api.deleteAccount(a.id).then(refresh, (err: Error) => setAvviso(err.message));
                    }}
                  >
                    <Trash2 size={16} />
                  </button>
                </div>
              ))}
            </div>
            <div className="dialog-foot">
              <span className="grow muted">{tr`Password e accessi restano cifrati sul server e non tornano mai al browser.`}</span>
              <button className="btn primary" onClick={() => setEditing({ input: newAccountInput(accounts.map((a) => a.color), defaults) })}>
                <Plus size={15} /> {tr`Aggiungi casella`}
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
