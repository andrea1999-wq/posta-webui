import { useQueryClient } from '@tanstack/react-query';
import { Pencil, Plus, Trash2, X } from 'lucide-react';
import { useState } from 'react';
import { useMe } from '../../core/hooks';
import { confirm } from '../../core/dialogs';
import type { AccountDefaults, AccountInput, AccountView, OauthProvider } from '../../../../shared/types';
import { missing, newAccountInput, firstView, markViewed } from '../accountForm';
import { api } from '../../core/api';
import { FirstSetup } from '../../settings/components/ServerSignIns';
import { tr } from '../../core/language';
import { AccountForm, fromView } from './AccountForm';

export const EMPTIES: AccountDefaults = {
  name: '',
  displayName: '',
  email: '',
  imap: { host: '', port: 993, tls: 'tls', user: '' },
  smtp: { host: '', port: 465, tls: 'tls', user: '' },
  password: false,
};
export function AccountsDialog({
  accounts,
  defaults,
  signIns,
  provider,
  onSetUp,
  onClose,
  startWithNew,
}: {
  accounts: AccountView[];
  defaults: AccountDefaults;
  signIns: OauthProvider[];
  /** Manages the server: at first start sets up Google's and Microsoft's sign-ins. */
  provider: boolean;
  onSetUp: () => void;
  onClose: () => void;
  startWithNew?: boolean;
}) {
  const qc = useQueryClient();
  const sounds = useMe().data?.preferences.accountSounds;
  const [editing, setEditing] = useState<{ id?: string; oauth?: OauthProvider | null; input: AccountInput } | null>(
    startWithNew
      ? {
          input: newAccountInput(
            accounts.map((a) => a.color),
            defaults,
          ),
        }
      : null,
  );
  const [notice, setNotice] = useState<string | null>(null);
  const missingSignIns = missing(signIns);
  const [before, setBefore] = useState(() => !!startWithNew && provider && missingSignIns.length > 0 && !firstView());
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: ['me'] });
    void qc.invalidateQueries({ queryKey: ['accounts'] });
    void qc.invalidateQueries({ queryKey: ['folders'] });
    void qc.invalidateQueries({ queryKey: ['messages'] });
  };

  if (before)
    return (
      <div className="overlay">
        <div className="dialog" role="dialog" aria-modal="true">
          <FirstSetup
            missingSignIns={missingSignIns}
            onClose={onClose}
            onContinue={() => {
              markViewed();
              setBefore(false);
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
            otherAccounts={accounts.filter((a) => a.id !== editing.id)}
            id={editing.id}
            sound={(editing.id && sounds?.[editing.id]) || ''}
            oauth={editing.oauth}
            signIns={signIns}
            onSetUp={provider ? onSetUp : undefined}
            onCancel={() => (accounts.length ? setEditing(null) : onClose())}
            onDone={(a) => {
              setNotice(a ?? null);
              refresh();
              setEditing(null);
            }}
          />
        ) : (
          <>
            <div className="dialog-body">
              {notice && (
                <div className="banner" role="status">
                  {notice}
                </div>
              )}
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
                  <button
                    className="icon-btn"
                    title={tr`Modifica`}
                    onClick={() => setEditing({ id: a.id, oauth: a.oauth, input: fromView(a) })}
                  >
                    <Pencil size={16} />
                  </button>
                  <button
                    className="icon-btn"
                    title={tr`Togli`}
                    onClick={async () => {
                      if (
                        !(await confirm(tr`Togliere ${a.name}?`, tr`Togli`, {
                          text: tr`La posta sul server resta dov'è.`,
                          danger: true,
                        }))
                      )
                        return;
                      setNotice(null);
                      // With mail still in the outbox the server refuses and says what to do.
                      await api.deleteAccount(a.id).then(refresh, (err: Error) => setNotice(err.message));
                    }}
                  >
                    <Trash2 size={16} />
                  </button>
                </div>
              ))}
            </div>
            <div className="dialog-foot">
              <span className="grow muted">{tr`Password e accessi restano cifrati sul server e non tornano mai al browser.`}</span>
              <button
                className="btn primary"
                onClick={() =>
                  setEditing({
                    input: newAccountInput(
                      accounts.map((a) => a.color),
                      defaults,
                    ),
                  })
                }
              >
                <Plus size={15} /> {tr`Aggiungi casella`}
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
