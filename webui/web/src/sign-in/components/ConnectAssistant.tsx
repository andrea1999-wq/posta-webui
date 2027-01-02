import { useQuery } from '@tanstack/react-query';
import { useEffect, useState } from 'react';
import type { AssistantScope } from '../../../../shared/types';
import { api } from '../../core/api';
import { useAccounts } from '../../core/hooks';
import { tr } from '../../core/language';
import { AssistantChoices } from '../../settings/components/AssistantSettings';
import { forgetAssistant, waitingAssistant } from '../connectAssistant';

/** Never pre-selected: sending alone is for whoever asks for it. */
const ORDINARY: AssistantScope[] = ['mail:read', 'mail:draft', 'calendar:read'];

/**
 * An assistant (ChatGPT, Claude…) sent the user here to be allowed in. Never automatic: someone else may have sent
 * the link. The user sees which site gets the permission, chooses what it may do and confirms with the password.
 */
export function ConnectAssistant({ name, close }: { name: string; close: () => void }) {
  const [asked] = useState(() => waitingAssistant() ?? '');
  const { data: who, error: refused } = useQuery({
    queryKey: ['assistants', 'request', asked],
    queryFn: () => api.assistantRequest(asked),
    retry: false,
  });
  const mailboxes = useAccounts(true).data ?? [];
  const [permissions, setPermissions] = useState<Set<AssistantScope>>(new Set(ORDINARY));
  const [choices, setChoices] = useState<Set<string> | null>(null);
  const [days, setDays] = useState('90');
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // What it asks for is already ticked, except sending by itself.
  useEffect(() => {
    const wanted = who?.scopes.filter((s) => s !== 'mail:send') ?? [];
    if (wanted.length) setPermissions(new Set(wanted));
  }, [who]);
  const leave = (to?: string) => {
    forgetAssistant();
    if (to) window.location.href = to;
    else close();
  };
  const go = async () => {
    setBusy(true);
    setError(null);
    try {
      const r = await api.grantAssistant({
        request: Object.fromEntries(new URLSearchParams(asked)),
        scopes: [...permissions],
        accounts: choices && [...choices],
        days: days ? Number(days) : null,
        password,
      });
      leave(r.redirect);
    } catch (e) {
      setError((e as Error).message);
      setBusy(false);
    }
  };
  return (
    <div className="login">
      <div className="login-card">
        <img className="brand-mark" src="/favicon.svg" alt="" />
        <h1>{who ? tr`Collegare ${who.name}?` : tr`Collegare un assistente?`}</h1>
        {refused && (
          <div className="error-text" role="alert">
            {(refused as Error).message}
          </div>
        )}
        {who && (
          <form
            className="password-form"
            onSubmit={(e) => {
              e.preventDefault();
              void go();
            }}
          >
            <div className="muted">{tr`${who.name} chiede di usare la tua Posta come ${name}. Il permesso va al sito ${who.site}: continua solo se l'hai appena chiesto tu da lì.`}</div>
            {!who.known && (
              <div className="error-text">{tr`Attenzione: ${who.site} non è fra i siti degli assistenti più noti. Se non sei sicuro, annulla.`}</div>
            )}
            <AssistantChoices
              mailboxes={mailboxes}
              permissions={permissions}
              setPermissions={setPermissions}
              choices={choices}
              setChoices={setChoices}
              days={days}
              setDays={setDays}
              password={password}
              setPassword={setPassword}
            />
            {error && (
              <div className="error-text" role="alert">
                {error}
              </div>
            )}
            <button className="btn primary" disabled={busy || !permissions.size || choices?.size === 0}>
              {tr`Collega`}
            </button>
          </form>
        )}
        <button type="button" className="btn ghost" onClick={() => leave(who?.refuse)}>
          {who ? tr`Annulla` : tr`Chiudi`}
        </button>
      </div>
    </div>
  );
}
