import { useEffect, useRef, useState, type ReactNode } from 'react';
import { tr } from './lingua';

/** Le domande di Posta, al posto delle finestre del browser. Una sola alla volta, sopra a tutto il resto. */
export interface Scelta<T> {
  valore: T;
  testo: string;
  /** Una riga sotto, quando la scelta va spiegata. */
  nota?: string;
  icona?: ReactNode;
}
interface Aperta {
  titolo: string;
  testo?: string;
  /** Con le spiegazioni, una sotto l'altra. */
  scelte?: Scelta<unknown>[];
  si?: { testo: string; pericolo?: boolean };
  campo?: { segnaposto: string };
  rispondi: (v: unknown) => void;
}

let mostra: ((d: Aperta | null) => void) | null = null;
let aperta: Aperta | null = null;

function chiudi(v: unknown) {
  const d = aperta;
  aperta = null;
  mostra?.(null);
  d?.rispondi(v);
}
/** Null se si rinuncia. Una domanda nuova toglie quella di prima, come se si fosse rinunciato. */
function apri<T>(d: Omit<Aperta, 'rispondi'>): Promise<T | null> {
  chiudi(null);
  return new Promise((ok) => {
    // Chi l'ha chiesta riprende da dov'era.
    const prima = document.activeElement as HTMLElement | null;
    aperta = { ...d, rispondi: (v) => (prima?.focus?.({ preventScroll: true }), ok(v as T | null)) };
    if (mostra) mostra(aperta);
    else chiudi(null);
  });
}

export const conferma = (titolo: string, si: string, extra: { testo?: string; pericolo?: boolean } = {}): Promise<boolean> =>
  apri<true>({ titolo, testo: extra.testo, si: { testo: si, pericolo: extra.pericolo } }).then((r) => r === true);
export const scegli = <T,>(titolo: string, scelte: Scelta<T>[], testo?: string): Promise<T | null> => apri<T>({ titolo, testo, scelte });
export const scrivi = (titolo: string, segnaposto: string, si: string): Promise<string | null> => apri<string>({ titolo, campo: { segnaposto }, si: { testo: si } });

/** Dove compaiono: una volta sola, accanto all'app. */
export function Domande() {
  const [d, setD] = useState<Aperta | null>(null);
  const [testo, setTesto] = useState('');
  const box = useRef<HTMLFormElement>(null);
  useEffect(() => {
    mostra = (x) => {
      setTesto('');
      setD(x);
    };
    return () => {
      mostra = null;
    };
  }, []);
  useEffect(() => {
    if (!d) return;
    box.current?.querySelector<HTMLElement>('[data-primo]')?.focus({ preventScroll: true });
    // I tasti restano qui: sotto ci sono scorciatoie che eliminano, archiviano o chiudono.
    const tasti = (e: KeyboardEvent) => {
      e.stopImmediatePropagation();
      if (e.key === 'Escape') {
        e.preventDefault();
        chiudi(null);
      } else if (e.key === 'Tab') {
        const l = [...(box.current?.querySelectorAll<HTMLElement>('button:not(:disabled), input') ?? [])];
        const i = l.indexOf(document.activeElement as HTMLElement);
        e.preventDefault();
        l[(i + (e.shiftKey ? -1 : 1) + l.length) % l.length]?.focus();
      }
    };
    const indietro = () => chiudi(null);
    window.addEventListener('keydown', tasti, true);
    window.addEventListener('popstate', indietro, true);
    return () => {
      window.removeEventListener('keydown', tasti, true);
      window.removeEventListener('popstate', indietro, true);
    };
  }, [d]);
  if (!d) return null;
  return (
    <div className="overlay domanda" onMouseDown={(e) => e.target === e.currentTarget && chiudi(null)}>
      <form
        ref={box}
        className="dialog"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="domanda-titolo"
        onSubmit={(e) => {
          e.preventDefault();
          chiudi(d.campo ? testo.trim() || null : true);
        }}
      >
        <h2 id="domanda-titolo">{d.titolo}</h2>
        {d.testo && <p>{d.testo}</p>}
        {d.campo && <input className="input" data-primo inputMode="url" autoComplete="off" autoCapitalize="none" placeholder={d.campo.segnaposto} aria-label={d.titolo} value={testo} onChange={(e) => setTesto(e.target.value)} />}
        {d.scelte && (
          <div className="domanda-scelte">
            {d.scelte.map((s, i) => (
              <button type="button" key={i} data-primo={i === 0 ? '' : undefined} onClick={() => chiudi(s.valore)}>
                {s.icona}
                <span>
                  <b>{s.testo}</b>
                  {s.nota && <small>{s.nota}</small>}
                </span>
              </button>
            ))}
          </div>
        )}
        <div className="domanda-piede">
          <button type="button" className="btn" data-primo={d.si?.pericolo ? '' : undefined} onClick={() => chiudi(null)}>
            {tr`Annulla`}
          </button>
          {d.si && (
            <button type="submit" className={`btn ${d.si.pericolo ? 'pieno-rosso' : 'primary'}`} data-primo={!d.si.pericolo && !d.campo ? '' : undefined}>
              {d.si.testo}
            </button>
          )}
        </div>
      </form>
    </div>
  );
}
