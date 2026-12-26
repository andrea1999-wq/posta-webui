import { useEffect, useState } from 'react';
import { partenza } from '../sendDelay';

/** "Leaves in 12 seconds", updated every second. */
export function Conto({ parte }: { parte: number }) {
  const [ora, setOra] = useState(Date.now);
  useEffect(() => {
    const t = window.setInterval(() => setOra(Date.now()), 250);
    return () => window.clearInterval(t);
  }, []);
  // `off`: a screen reader must not repeat it every second.
  return <span role="timer" aria-live="off" style={{ fontVariantNumeric: 'tabular-nums' }}>{partenza(parte - ora)}</span>;
}
