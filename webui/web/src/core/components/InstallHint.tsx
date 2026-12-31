import { Share, X } from 'lucide-react';
import { useState } from 'react';
import { tr } from '../language';

const KEY = 'invitoHome';

/** In Safari on iPhone and iPad, once: how to have Posta as an app. iOS doesn't let a page offer it by itself. */
export function InstallHint() {
  const [wasSeen, setWasSeen] = useState(() => localStorage.getItem(KEY) === '1');
  if (wasSeen) return null;
  return (
    <aside className="invito-home" aria-label={tr`Posta come app`}>
      <Share size={22} aria-hidden="true" />
      <div>
        <b>{tr`Posta come app`}</b>
        <p>{tr`Tocca Condividi e “Aggiungi alla schermata Home”: si apre a tutto schermo e arrivano le notifiche.`}</p>
      </div>
      <button
        className="icon-btn"
        title={tr`Chiudi`}
        aria-label={tr`Chiudi`}
        onClick={() => (localStorage.setItem(KEY, '1'), setWasSeen(true))}
      >
        <X size={19} />
      </button>
    </aside>
  );
}
