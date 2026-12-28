import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { conferma } from '../../core/dialogs';
import type { Preferences } from '../../../../shared/types';
import { api } from '../../core/api';
import { tr } from '../../core/language';

/** The "Looks like spam" warning and what the filter has learnt. */
export function SpamSettings({ prefs, save }: { prefs: Preferences; save: (p: Preferences) => Promise<void> }) {
  const qc = useQueryClient();
  const q = useQuery({ queryKey: ['spam'], queryFn: api.spamLearned, enabled: prefs.spamFilter });
  const [stato, setStato] = useState<'' | 'impara' | { errore: string }>('');
  const fai = async (cosa: () => Promise<{ spam: number; ham: number; errors?: { error: string }[] }>) => {
    setStato('impara');
    try {
      const r = await cosa();
      qc.setQueryData(['spam'], { spam: r.spam, ham: r.ham });
      setStato(r.errors?.length ? { errore: r.errors.map((e) => e.error).join(' ') } : '');
      void qc.invalidateQueries({ queryKey: ['messages'] });
      void qc.invalidateQueries({ queryKey: ['message'] });
    } catch (err) {
      setStato({ errore: (err as Error).message });
    }
  };
  return (
    <div>
      <label className="check">
        <input
          type="checkbox"
          checked={prefs.spamFilter}
          onChange={(e) => void save({ ...prefs, spamFilter: e.target.checked }).then(() => Promise.all([['messages'], ['message']].map((queryKey) => qc.invalidateQueries({ queryKey }))))}
        />
        {tr`Avvisami se un messaggio sembra spam`}
      </label>
      <div className="hint">
        {tr`Impara da ciò che segni con “È spam” e “Non è spam”. Il messaggio resta in arrivo: decidi tu. Tutto avviene sul tuo server, che non conserva le parole ma solo impronte illeggibili.`}
      </div>
      {prefs.spamFilter && (
        <>
          <div className="spam-azioni">
            <button className="btn" disabled={stato === 'impara'} onClick={() => void fai(api.spamLearn)}>
              {stato === 'impara' ? tr`Un momento…` : tr`Impara dalla posta che ho già`}
            </button>
            {!!q.data && q.data.spam + q.data.ham > 0 && (
              <button className="btn ghost" disabled={stato === 'impara'} onClick={async () => (await conferma(tr`Dimenticare tutto quello che il filtro ha imparato?`, tr`Dimentica tutto`, { pericolo: true })) && void fai(api.spamForget)}>
                {tr`Dimentica tutto`}
              </button>
            )}
          </div>
          {q.data && <div className="hint">{tr`Messaggi imparati: ${q.data.spam} di spam, ${q.data.ham} buoni. Per riconoscere le parole ne servono almeno 10 e 10.`}</div>}
          {typeof stato === 'object' && <div className="error-text">{stato.errore}</div>}
        </>
      )}
    </div>
  );
}
