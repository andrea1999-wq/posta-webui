import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { confirm } from '../../core/dialogs';
import type { Preferences } from '../../../../shared/types';
import { api } from '../../core/api';
import { tr } from '../../core/language';

/** The "Looks like spam" warning and what the filter has learnt. */
export function SpamSettings({ prefs, save }: { prefs: Preferences; save: (p: Preferences) => Promise<void> }) {
  const qc = useQueryClient();
  const q = useQuery({ queryKey: ['spam'], queryFn: api.spamLearned, enabled: prefs.spamFilter });
  const [state, setState] = useState<'' | 'impara' | { error: string }>('');
  const perform = async (what: () => Promise<{ spam: number; ham: number; errors?: { error: string }[] }>) => {
    setState('impara');
    try {
      const r = await what();
      qc.setQueryData(['spam'], { spam: r.spam, ham: r.ham });
      setState(r.errors?.length ? { error: r.errors.map((e) => e.error).join(' ') } : '');
      void qc.invalidateQueries({ queryKey: ['messages'] });
      void qc.invalidateQueries({ queryKey: ['message'] });
    } catch (err) {
      setState({ error: (err as Error).message });
    }
  };
  return (
    <div>
      <label className="check">
        <input
          type="checkbox"
          checked={prefs.spamFilter}
          onChange={(e) =>
            void save({ ...prefs, spamFilter: e.target.checked }).then(() =>
              Promise.all([['messages'], ['message']].map((queryKey) => qc.invalidateQueries({ queryKey }))),
            )
          }
        />
        {tr`Avvisami se un messaggio sembra spam`}
      </label>
      <div className="hint">
        {tr`Impara da ciò che segni con “È spam” e “Non è spam”. Il messaggio resta in arrivo: decidi tu. Tutto avviene sul tuo server, che non conserva le parole ma solo impronte illeggibili.`}
      </div>
      {prefs.spamFilter && (
        <>
          <div className="spam-azioni">
            <button className="btn" disabled={state === 'impara'} onClick={() => void perform(api.spamLearn)}>
              {state === 'impara' ? tr`Un momento…` : tr`Impara dalla posta che ho già`}
            </button>
            {!!q.data && q.data.spam + q.data.ham > 0 && (
              <button
                className="btn ghost"
                disabled={state === 'impara'}
                onClick={async () =>
                  (await confirm(tr`Dimenticare tutto quello che il filtro ha imparato?`, tr`Dimentica tutto`, {
                    danger: true,
                  })) && void perform(api.spamForget)
                }
              >
                {tr`Dimentica tutto`}
              </button>
            )}
          </div>
          {q.data && (
            <div className="hint">{tr`Messaggi imparati: ${q.data.spam} di spam, ${q.data.ham} buoni. Per riconoscere le parole ne servono almeno 10 e 10.`}</div>
          )}
          {typeof state === 'object' && <div className="error-text">{state.error}</div>}
        </>
      )}
    </div>
  );
}
