import { useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import type { Preferences, Sound } from '../../../../shared/types';
import { api } from '../../core/api';
import { useAccounts } from '../../core/hooks';
import { tr } from '../../core/language';
import { SoundPicker } from '../../mailboxes/components/SoundPicker';

/** A sound for each mailbox. `saved`: the preferences as the server has them now, so that the next change doesn't bring the old ones back. */
export function AccountSounds({
  sounds,
  saved,
}: {
  sounds: Preferences['accountSounds'];
  saved: (p: Preferences) => void;
}) {
  const qc = useQueryClient();
  const accounts = useAccounts(true).data ?? [];
  const [error, setError] = useState('');
  if (!accounts.length) return null;
  const choose = async (id: string, sound: Sound | '') => {
    setError('');
    try {
      saved(await api.accountSound(id, sound));
      await qc.invalidateQueries({ queryKey: ['me'] });
    } catch (err) {
      setError((err as Error).message);
    }
  };
  return (
    <div>
      <span className="label">{tr`Suono di ogni casella`}</span>
      {accounts.map((a) => (
        <div key={a.id}>
          <label className="hint" htmlFor={`sound-${a.id}`}>
            {a.name}
          </label>
          <SoundPicker id={`sound-${a.id}`} value={sounds[a.id] ?? ''} onChange={(s) => void choose(a.id, s)} />
        </div>
      ))}
      <div className="hint">{tr`Vale su tutti i dispositivi. Nel browser si sente se Posta è aperta in una scheda; a scheda chiusa decide il browser. Su iPhone e iPad decide sempre il sistema.`}</div>
      {error && (
        <div className="error-text" role="alert">
          {error}
        </div>
      )}
    </div>
  );
}
