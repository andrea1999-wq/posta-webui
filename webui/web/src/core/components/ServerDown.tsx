import { useEffect, useRef } from 'react';
import { ServerOff } from 'lucide-react';
import { tr } from '../language';

const EVERY = 5000;

/** The whole page when the server can't be reached at the start: it tries again by itself. */
export function ServerDown({ retry }: { retry: () => void }) {
  const perform = useRef(retry);
  perform.current = retry;
  useEffect(() => {
    const t = window.setInterval(() => document.visibilityState === 'visible' && perform.current(), EVERY);
    return () => window.clearInterval(t);
  }, []);
  return (
    <div className="center" role="alert">
      <div className="fermo">
        <ServerOff size={44} />
        <h2>{tr`Il server non risponde`}</h2>
        <p>{tr`Forse si sta riavviando, oppure manca la rete o la VPN. Riprovo da sola ogni pochi secondi.`}</p>
        <button className="btn primary" onClick={retry}>{tr`Riprova`}</button>
      </div>
    </div>
  );
}
