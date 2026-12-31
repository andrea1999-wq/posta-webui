import { useEffect, useRef, useState, type ReactNode } from 'react';
import { X } from 'lucide-react';
import type { Address } from '../../../../shared/types';
import { api } from '../../core/api';
import { tr } from '../../core/language';
import { closedBySpace, split, addresses, readAddress, looksValid } from '../recipients';
import { displayName, formatAddress } from '../../core/util';

const FEW = 5;

/** Who a message was sent to: To, Cc and Bcc each on its own line, every person in their own box. */
export function Recipients({ to, cc, bcc = [] }: { to: Address[]; cc: Address[]; bcc?: Address[] }) {
  const [all, setAll] = useState(false);
  const rows: [string, Address[]][] = [
    [tr`A`, to],
    ['Cc', cc],
    [tr`Ccn`, bcc],
  ];
  return rows
    .filter(([, l], i) => i === 0 || l.length > 0)
    .map(([name, l]) => {
      const visible = all ? l : l.slice(0, FEW);
      return (
        <div className="dest-riga" key={name}>
          <span className="dest-nome">{name}</span>
          <span className="dest-elenco">
            {visible.map((a, n) => (
              <span className="dest" key={n} title={a.address}>
                {displayName(a)}
              </span>
            ))}
            {l.length === 0 && <span className="muted">{tr`(nascosti)`}</span>}
            {l.length > visible.length && (
              <button
                className="dest"
                title={tr`Mostra tutti`}
                onClick={(e) => {
                  e.stopPropagation();
                  setAll(true);
                }}
              >
                +{l.length - visible.length}
              </button>
            )}
          </span>
        </div>
      );
    });
}

type Mailbox = { email: string; name: string; color: string };
/** Which of one's own mailboxes the message is in. */
export function MailboxOf({ c }: { c: Mailbox }) {
  return (
    <span className="msg-casella" title={tr`Casella`}>
      <span className="acct-dot" style={{ background: c.color }} title={c.name} />
      <span className="msg-casella-nome">{c.email}</span>
    </span>
  );
}

/** Everything the header leaves out, one thing per line: names with their address, the whole date, the mailbox. */
export function Details({
  from,
  to,
  cc,
  bcc = [],
  data,
  mailbox,
}: {
  from: Address[];
  to: Address[];
  cc: Address[];
  bcc?: Address[];
  data: string;
  mailbox?: Mailbox;
}) {
  const folks: [string, Address[]][] = [
    [tr`Da`, from],
    [tr`A`, to],
    ['Cc', cc],
    [tr`Ccn`, bcc],
  ];
  return (
    <dl className="msg-dettagli">
      {folks
        .filter(([, l], i) => i < 2 || l.length > 0)
        .map(([name, l]) => (
          <div key={name}>
            <dt>{name}</dt>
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
      {mailbox && (
        <div>
          <dt>{tr`Casella`}</dt>
          <dd>
            <MailboxOf c={mailbox} />
          </dd>
        </div>
      )}
    </dl>
  );
}

/** The name in a box: pressed, it shows the address it was hiding, and back. An address alone, or any box kept pressed or pressed twice in a row, goes back to being text to correct. */
export function RecipientText({
  a,
  isOpen,
  onOpen,
  onCorrect,
}: {
  a: Address;
  isOpen: boolean;
  onOpen: (yes: boolean) => void;
  onCorrect: () => void;
}) {
  const name = displayName(a);
  const hides = name !== a.address && looksValid(a.address);
  const held = useRef(0);
  const leave = () => window.clearTimeout(held.current);
  useEffect(() => leave, []);
  return (
    <button
      type="button"
      className="dest-testo"
      title={tr`Tieni premuto per modificare`}
      onPointerDown={() => {
        leave();
        held.current = window.setTimeout(onCorrect, 500);
      }}
      onPointerUp={leave}
      onPointerLeave={leave}
      onPointerCancel={leave}
      onContextMenu={(e) => e.preventDefault()}
      onClick={() => (hides ? onOpen(!isOpen) : onCorrect())}
      onDoubleClick={hides ? onCorrect : undefined}
    >
      {hides && isOpen ? a.address : name}
    </button>
  );
}

/**
 * A field for addresses: each one, once written, becomes a box with its own ×. `value` stays the plain text the
 * server reads ("Anna <anna@example.com>, bruno@example.com").
 */
export function AddressInput({
  label,
  value,
  onChange,
  extra,
}: {
  label: string;
  value: string;
  onChange: (v: string) => void;
  extra?: ReactNode;
}) {
  const [suggestions, setSuggestions] = useState<{ name: string; address: string }[]>([]);
  const [active, setActive] = useState(0);
  const [focused, setFocused] = useState(false);
  /** Those showing the address in place of the name. */
  const [opened, setOpened] = useState<ReadonlySet<string>>(new Set());
  /** What is still being written: the last piece of `value`. */
  const [text, setText] = useState('');
  const all = addresses(value);
  const completed = text.trim() ? all.slice(0, -1) : all;
  const token = text.trim();

  const put = (who: string[], rest: string) => {
    setText(rest);
    onChange([...who, rest.trim()].filter(Boolean).join(', '));
  };
  const write = (t: string) => {
    const pieces = split(t);
    if (closedBySpace(pieces[pieces.length - 1]!)) pieces.push('');
    const rest = pieces.pop()!;
    put([...completed, ...pieces.map((x) => x.trim()).filter(Boolean)], rest.trimStart());
  };
  const field = useRef<HTMLInputElement>(null);
  const close = () => token && put([...completed, token], '');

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
    put([...completed, formatAddress(s)], '');
    setSuggestions([]);
  };

  return (
    <div className="field field-dest">
      <label>{label}</label>
      <div
        className="dest-scrivi"
        onMouseDown={(e) =>
          e.target === e.currentTarget && (e.preventDefault(), e.currentTarget.querySelector('input')?.focus())
        }
      >
        {completed.map((x, i) => {
          const a = readAddress(x);
          const remaining = completed.filter((_, n) => n !== i);
          return (
            <span
              className={`dest ${looksValid(a.address) ? '' : 'sbagliato'}`}
              key={`${i} ${x}`}
              title={looksValid(a.address) ? a.address : tr`Indirizzo da controllare: ${a.address}`}
            >
              <RecipientText
                a={a}
                isOpen={opened.has(x)}
                onOpen={(yes) => setOpened((l) => new Set(yes ? [...l, x] : [...l].filter((y) => y !== x)))}
                onCorrect={() => {
                  put(token ? [...remaining, token] : remaining, x);
                  field.current?.focus();
                }}
              />
              <button
                type="button"
                className="dest-via"
                title={tr`Togli`}
                aria-label={tr`Togli ${a.address}`}
                onClick={() => put(remaining, text)}
              >
                <X size={12} />
              </button>
            </span>
          );
        })}
        <input
          ref={field}
          value={text}
          aria-label={label}
          inputMode="email"
          onChange={(e) => write(e.target.value)}
          onFocus={() => setFocused(true)}
          onBlur={() => {
            close();
            setFocused(false);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Backspace' && !text && completed.length) {
              e.preventDefault();
              put(completed.slice(0, -1), completed[completed.length - 1]!);
              return;
            }
            if (!suggestions.length) {
              if (e.key === 'Enter' && token) {
                e.preventDefault();
                close();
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
            <button
              key={s.address}
              className={i === active ? 'on' : ''}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => pick(s)}
            >
              {s.name ? `${s.name} <${s.address}>` : s.address}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
