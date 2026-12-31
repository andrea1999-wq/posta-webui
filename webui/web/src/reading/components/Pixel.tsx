import { Ban, Check, ScanEye } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { MessageDetail } from '../../../../shared/types';
import { tr } from '../../core/language';
import { pixelNotice, pixelPassed } from '../pixel';

interface Props {
  d: MessageDetail;
  busy: boolean;
  /** Only this time, in this message. */
  onAllowOnce: () => void;
  /** An address or a domain: yes or no, from now on. */
  onAllow: (who: string, yes: boolean) => void;
}

/** A message's tracking pixels: an icon, and tapping it who is behind them and whom to allow. */
export function Pixel({ d, busy, onAllowOnce, onAllow }: Props) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === 'Escape' : !ref.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('mousedown', close);
    document.addEventListener('keydown', close);
    return () => {
      document.removeEventListener('mousedown', close);
      document.removeEventListener('keydown', close);
    };
  }, [open]);
  const t = d.trackers;
  if (!t || (!t.count && !t.passed.length)) return null;
  const phrases = [
    ...(t.count ? [pixelNotice(t, d.remoteContentLoaded)] : []),
    ...(t.passed.length ? [pixelPassed(t)] : []),
  ];
  const who = [...new Set([...t.names, ...t.passed])];
  // They know, or may already know, that the message was opened.
  const passes = t.passed.length > 0 || (!t.blocked && d.remoteContentLoaded);
  const address = d.from[0]?.address;
  const perform = (what: () => void) => () => {
    setOpen(false);
    what();
  };
  return (
    <div className="menu-wrap pixel" ref={ref} onClick={(e) => e.stopPropagation()}>
      <button
        className={`icon-btn check-btn ${passes ? 'passa' : ''}`}
        title={phrases.join(' ')}
        aria-label={tr`Pixel di tracciamento`}
        aria-haspopup="dialog"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
      >
        <ScanEye size={17} />
      </button>
      {open && (
        <div className="menu pixel-menu" role="dialog" aria-label={tr`Pixel di tracciamento`}>
          <div className="menu-label">{tr`Pixel di tracciamento`}</div>
          {phrases.map((f) => (
            <p key={f}>{f}</p>
          ))}
          <ul>
            {who.map((n) => (
              <li key={n}>{n}</li>
            ))}
          </ul>
          {t.blocked && t.count > 0 && (
            <>
              <div className="menu-label">{tr`Lascia che sappia quando apri`}</div>
              <button disabled={busy} onClick={perform(onAllowOnce)}>
                <Check size={16} />
                <span className="grow">{tr`Solo per questo messaggio`}</span>
              </button>
              {address && d.senderDomain && !d.allowlistSkipped && (
                <>
                  <button disabled={busy} onClick={perform(() => onAllow(address, true))}>
                    <Check size={16} />
                    <span className="grow">{tr`Sempre a ${address}`}</span>
                  </button>
                  <button disabled={busy} onClick={perform(() => onAllow(d.senderDomain!.domain, true))}>
                    <Check size={16} />
                    <span className="grow">{tr`Sempre a tutto ${d.senderDomain.display}`}</span>
                  </button>
                </>
              )}
            </>
          )}
          {t.allowedBy && (
            <button disabled={busy} onClick={perform(() => onAllow(t.allowedBy!, false))}>
              <Ban size={16} />
              <span className="grow">{tr`Blocca di nuovo ${t.allowedBy}`}</span>
            </button>
          )}
        </div>
      )}
    </div>
  );
}
