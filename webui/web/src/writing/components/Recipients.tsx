import { useEffect, useRef, useState, type ReactNode } from 'react';
import { X } from 'lucide-react';
import type { Address } from '../../../../shared/types';
import { api } from '../../core/api';
import { tr } from '../../core/language';
import { chiusoDaSpazio, dividi, indirizzi, leggiIndirizzo, sembraValido } from '../recipients';
import { displayName, formatAddress } from '../../core/util';

const POCHI = 5;

/** Who a message was sent to: To, Cc and Bcc each on its own line, every person in their own box. */
export function Destinatari({ to, cc, bcc = [] }: { to: Address[]; cc: Address[]; bcc?: Address[] }) {
  const [tutti, setTutti] = useState(false);
  const righe: [string, Address[]][] = [[tr`A`, to], ['Cc', cc], [tr`Ccn`, bcc]];
  return righe
    .filter(([, l], i) => i === 0 || l.length > 0)
    .map(([nome, l]) => {
      const visti = tutti ? l : l.slice(0, POCHI);
      return (
        <div className="dest-riga" key={nome}>
          <span className="dest-nome">{nome}</span>
          <span className="dest-elenco">
            {visti.map((a, n) => (
              <span className="dest" key={n} title={a.address}>
                {displayName(a)}
              </span>
            ))}
            {l.length === 0 && <span className="muted">{tr`(nascosti)`}</span>}
            {l.length > visti.length && (
              <button
                className="dest"
                title={tr`Mostra tutti`}
                onClick={(e) => {
                  e.stopPropagation();
                  setTutti(true);
                }}
              >
                +{l.length - visti.length}
              </button>
            )}
          </span>
        </div>
      );
    });
}

type Casella = { email: string; name: string; color: string };
/** Which of one's own mailboxes the message is in. */
export function CasellaDi({ c }: { c: Casella }) {
  return (
    <span className="msg-casella" title={tr`Casella`}>
      <span className="acct-dot" style={{ background: c.color }} title={c.name} />
      <span className="msg-casella-nome">{c.email}</span>
    </span>
  );
}

/** Everything the header leaves out, one thing per line: names with their address, the whole date, the mailbox. */
export function Dettagli({ from, to, cc, bcc = [], data, casella }: { from: Address[]; to: Address[]; cc: Address[]; bcc?: Address[]; data: string; casella?: Casella }) {
  const gente: [string, Address[]][] = [[tr`Da`, from], [tr`A`, to], ['Cc', cc], [tr`Ccn`, bcc]];
  return (
    <dl className="msg-dettagli">
      {gente
        .filter(([, l], i) => i < 2 || l.length > 0)
        .map(([nome, l]) => (
          <div key={nome}>
            <dt>{nome}</dt>
            <dd>
              {l.map((a, n) => (
                <span className="det-persona" key={n}>
                  {a.name && <b>{displayName(a)}</b>} <span>{a.address}</span>
                </span>
              ))}
              {l.length === 0 && tr`(nascosti)`}
            </dd>
          </div>
        ))}
      <div>
        <dt>{tr`Data`}</dt>
        <dd>{data}</dd>
      </div>
      {casella && (
        <div>
          <dt>{tr`Casella`}</dt>
          <dd>
            <CasellaDi c={casella} />
          </dd>
        </div>
      )}
    </dl>
  );
}

/** The name in a box: pressed, it shows the address it was hiding, and back. An address alone, or any box kept pressed or pressed twice in a row, goes back to being text to correct. */
export function TestoDestinatario({ a, aperto, onApri, onCorreggi }: { a: Address; aperto: boolean; onApri: (si: boolean) => void; onCorreggi: () => void }) {
  const nome = displayName(a);
  const nasconde = nome !== a.address && sembraValido(a.address);
  const tenuto = useRef(0);
  const lascia = () => window.clearTimeout(tenuto.current);
  useEffect(() => lascia, []);
  return (
    <button
      type="button"
      className="dest-testo"
      title={tr`Tieni premuto per modificare`}
      onPointerDown={() => {
        lascia();
        tenuto.current = window.setTimeout(onCorreggi, 500);
      }}
      onPointerUp={lascia}
      onPointerLeave={lascia}
      onPointerCancel={lascia}
      onContextMenu={(e) => e.preventDefault()}
      onClick={() => (nasconde ? onApri(!aperto) : onCorreggi())}
      onDoubleClick={nasconde ? onCorreggi : undefined}
    >
      {nasconde && aperto ? a.address : nome}
    </button>
  );
}

/**
 * A field for addresses: each one, once written, becomes a box with its own ×. `value` stays the plain text the
 * server reads ("Anna <anna@example.com>, bruno@example.com").
 */
export function AddressInput({ label, value, onChange, extra }: { label: string; value: string; onChange: (v: string) => void; extra?: ReactNode }) {
  const [suggestions, setSuggestions] = useState<{ name: string; address: string }[]>([]);
  const [active, setActive] = useState(0);
  const [focused, setFocused] = useState(false);
  /** Those showing the address in place of the name. */
  const [aperti, setAperti] = useState<ReadonlySet<string>>(new Set());
  /** What is still being written: the last piece of `value`. */
  const [testo, setTesto] = useState('');
  const tutti = indirizzi(value);
  const fatti = testo.trim() ? tutti.slice(0, -1) : tutti;
  const token = testo.trim();

  const metti = (chi: string[], resto: string) => {
    setTesto(resto);
    onChange([...chi, resto.trim()].filter(Boolean).join(', '));
  };
  const scrivi = (t: string) => {
    const pezzi = dividi(t);
    if (chiusoDaSpazio(pezzi[pezzi.length - 1]!)) pezzi.push('');
    const resto = pezzi.pop()!;
    metti([...fatti, ...pezzi.map((x) => x.trim()).filter(Boolean)], resto.trimStart());
  };
  const campo = useRef<HTMLInputElement>(null);
  const chiudi = () => token && metti([...fatti, token], '');

  useEffect(() => {
    if (!focused || token.length < 2) {
      setSuggestions([]);
      return;
    }
    const t = window.setTimeout(() => {
      api
        .recipients(token)
        .then((r) => {
          setSuggestions(r);
          setActive(0);
        })
        .catch(() => setSuggestions([]));
    }, 150);
    return () => window.clearTimeout(t);
  }, [token, focused]);

  const pick = (s: { name: string; address: string }) => {
    metti([...fatti, formatAddress(s)], '');
    setSuggestions([]);
  };

  return (
    <div className="field field-dest">
      <label>{label}</label>
      <div className="dest-scrivi" onMouseDown={(e) => e.target === e.currentTarget && (e.preventDefault(), e.currentTarget.querySelector('input')?.focus())}>
        {fatti.map((x, i) => {
          const a = leggiIndirizzo(x);
          const via = fatti.filter((_, n) => n !== i);
          return (
            <span className={`dest ${sembraValido(a.address) ? '' : 'sbagliato'}`} key={`${i} ${x}`} title={sembraValido(a.address) ? a.address : tr`Indirizzo da controllare: ${a.address}`}>
              <TestoDestinatario
                a={a}
                aperto={aperti.has(x)}
                onApri={(si) => setAperti((l) => new Set(si ? [...l, x] : [...l].filter((y) => y !== x)))}
                onCorreggi={() => {
                  metti(token ? [...via, token] : via, x);
                  campo.current?.focus();
                }}
              />
              <button type="button" className="dest-via" title={tr`Togli`} aria-label={tr`Togli ${a.address}`} onClick={() => metti(via, testo)}>
                <X size={12} />
              </button>
            </span>
          );
        })}
        <input
          ref={campo}
          value={testo}
          aria-label={label}
          inputMode="email"
          onChange={(e) => scrivi(e.target.value)}
          onFocus={() => setFocused(true)}
          onBlur={() => {
            chiudi();
            setFocused(false);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Backspace' && !testo && fatti.length) {
              e.preventDefault();
              metti(fatti.slice(0, -1), fatti[fatti.length - 1]!);
              return;
            }
            if (!suggestions.length) {
              if (e.key === 'Enter' && token) {
                e.preventDefault();
                chiudi();
              }
              return;
            }
            if (e.key === 'ArrowDown') {
              e.preventDefault();
              setActive((a) => Math.min(a + 1, suggestions.length - 1));
            } else if (e.key === 'ArrowUp') {
              e.preventDefault();
              setActive((a) => Math.max(a - 1, 0));
            } else if (e.key === 'Enter' || e.key === 'Tab') {
              e.preventDefault();
              pick(suggestions[active]!);
            } else if (e.key === 'Escape') setSuggestions([]);
          }}
          autoComplete="off"
          spellCheck={false}
        />
      </div>
      {extra}
      {focused && suggestions.length > 0 && (
        <div className="suggestions">
          {suggestions.map((s, i) => (
            <button key={s.address} className={i === active ? 'on' : ''} onMouseDown={(e) => e.preventDefault()} onClick={() => pick(s)}>
              {s.name ? `${s.name} <${s.address}>` : s.address}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
