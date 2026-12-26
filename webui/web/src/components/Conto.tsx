import { useEffect, useState } from 'react';
import { partenza } from '../attesa';

/** "Parte fra 12 secondi", aggiornato ogni secondo. */
export function Conto({ parte }: { parte: number }) {
  const [ora, setOra] = useState(Date.now);
  useEffect(() => {
    const t = window.setInterval(() => setOra(Date.now()), 250);
    return () => window.clearInterval(t);
  }, []);
  // `off`: un lettore di schermo non deve ripeterlo a ogni secondo.
  return <span role="timer" aria-live="off" style={{ fontVariantNumeric: 'tabular-nums' }}>{partenza(parte - ora)}</span>;
}
