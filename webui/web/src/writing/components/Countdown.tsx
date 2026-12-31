import { useEffect, useState } from 'react';
import { departure } from '../sendDelay';

/** "Leaves in 12 seconds", updated every second. */
export function Countdown({ leavesAt }: { leavesAt: number }) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), 250);
    return () => window.clearInterval(t);
  }, []);
  // `off`: a screen reader must not repeat it every second.
  return (
    <span role="timer" aria-live="off" style={{ fontVariantNumeric: 'tabular-nums' }}>
      {departure(leavesAt - now)}
    </span>
  );
}
