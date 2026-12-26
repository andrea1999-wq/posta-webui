import { Ban, Check, ScanEye } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { MessageDetail } from '../../../shared/types';
import { tr } from '../lingua';
import { avvisoPixel, pixelPassato } from '../pixel';

interface Props {
  d: MessageDetail;
  busy: boolean;
  /** Solo per questa volta, in questo messaggio. */
  onOra: () => void;
  /** Un indirizzo o un dominio: sì o no, da qui in poi. */
  onPermetti: (chi: string, si: boolean) => void;
}

/** I pixel di tracciamento di un messaggio: un'icona, e toccandola chi c'è dietro e a chi permetterli. */
export function Pixel({ d, busy, onOra, onPermetti }: Props) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const chiudi = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === 'Escape' : !ref.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('mousedown', chiudi);
    document.addEventListener('keydown', chiudi);
    return () => {
      document.removeEventListener('mousedown', chiudi);
      document.removeEventListener('keydown', chiudi);
    };
  }, [open]);
  const t = d.trackers;
  if (!t || (!t.count && !t.passed.length)) return null;
  const frasi = [...(t.count ? [avvisoPixel(t, d.remoteContentLoaded)] : []), ...(t.passed.length ? [pixelPassato(t)] : [])];
  const chi = [...new Set([...t.names, ...t.passed])];
  // Sanno, o possono già sapere, che il messaggio è stato aperto.
  const passa = t.passed.length > 0 || (!t.blocked && d.remoteContentLoaded);
  const indirizzo = d.from[0]?.address;
  const fai = (cosa: () => void) => () => {
    setOpen(false);
    cosa();
  };
  return (
    <div className="menu-wrap pixel" ref={ref} onClick={(e) => e.stopPropagation()}>
      <button className={`icon-btn check-btn ${passa ? 'passa' : ''}`} title={frasi.join(' ')} aria-label={tr`Pixel di tracciamento`} aria-haspopup="dialog" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        <ScanEye size={17} />
      </button>
      {open && (
        <div className="menu pixel-menu" role="dialog" aria-label={tr`Pixel di tracciamento`}>
          <div className="menu-label">{tr`Pixel di tracciamento`}</div>
          {frasi.map((f) => (
            <p key={f}>{f}</p>
          ))}
          <ul>
            {chi.map((n) => (
              <li key={n}>{n}</li>
            ))}
          </ul>
          {t.blocked && t.count > 0 && (
            <>
              <div className="menu-label">{tr`Lascia che sappia quando apri`}</div>
              <button disabled={busy} onClick={fai(onOra)}>
                <Check size={16} />
                <span className="grow">{tr`Solo per questo messaggio`}</span>
              </button>
              {indirizzo && d.senderDomain && !d.allowlistSkipped && (
                <>
                  <button disabled={busy} onClick={fai(() => onPermetti(indirizzo, true))}>
                    <Check size={16} />
                    <span className="grow">{tr`Sempre a ${indirizzo}`}</span>
                  </button>
                  <button disabled={busy} onClick={fai(() => onPermetti(d.senderDomain!.domain, true))}>
                    <Check size={16} />
                    <span className="grow">{tr`Sempre a tutto ${d.senderDomain.display}`}</span>
                  </button>
                </>
              )}
            </>
          )}
          {t.allowedBy && (
            <button disabled={busy} onClick={fai(() => onPermetti(t.allowedBy!, false))}>
              <Ban size={16} />
              <span className="grow">{tr`Blocca di nuovo ${t.allowedBy}`}</span>
            </button>
          )}
        </div>
      )}
    </div>
  );
}
