import { useEffect, useRef, useState, type ReactNode } from 'react';
import { tr } from './language';

/** Posta's questions, in place of the browser's windows. Only one at a time, on top of everything else. */
export interface Choice<T> {
  value: T;
  text: string;
  /** A line below, when the choice needs explaining. */
  note?: string;
  icon?: ReactNode;
}
interface OpenCard {
  title: string;
  text?: string;
  /** With the explanations, one below the other. */
  choices?: Choice<unknown>[];
  yes?: { text: string; danger?: boolean };
  field?: { placeholder: string };
  reply: (v: unknown) => void;
}

let show: ((d: OpenCard | null) => void) | null = null;
let opened: OpenCard | null = null;

function close(v: unknown) {
  const d = opened;
  opened = null;
  show?.(null);
  d?.reply(v);
}
/** Null if given up. A new question removes the previous one, as if it had been given up. */
function open<T>(d: Omit<OpenCard, 'reply'>): Promise<T | null> {
  close(null);
  return new Promise((ok) => {
    // Whoever asked resumes from where they were.
    const before = document.activeElement as HTMLElement | null;
    opened = { ...d, reply: (v) => (before?.focus?.({ preventScroll: true }), ok(v as T | null)) };
    if (show) show(opened);
    else close(null);
  });
}

export const confirm = (
  title: string,
  yes: string,
  extra: { text?: string; danger?: boolean } = {},
): Promise<boolean> =>
  open<true>({ title, text: extra.text, yes: { text: yes, danger: extra.danger } }).then((r) => r === true);
export const pick = <T,>(title: string, choices: Choice<T>[], text?: string): Promise<T | null> =>
  open<T>({ title, text, choices });
export const write = (title: string, placeholder: string, yes: string): Promise<string | null> =>
  open<string>({ title, field: { placeholder }, yes: { text: yes } });

/** Where they appear: only once, next to the app. */
export function Questions() {
  const [d, setD] = useState<OpenCard | null>(null);
  const [text, setText] = useState('');
  const box = useRef<HTMLFormElement>(null);
  useEffect(() => {
    show = (x) => {
      setText('');
      setD(x);
    };
    return () => {
      show = null;
    };
  }, []);
  useEffect(() => {
    if (!d) return;
    box.current?.querySelector<HTMLElement>('[data-primo]')?.focus({ preventScroll: true });
    // Keys stay here: underneath are shortcuts that delete, archive or close.
    const buttons = (e: KeyboardEvent) => {
      e.stopImmediatePropagation();
      if (e.key === 'Escape') {
        e.preventDefault();
        close(null);
      } else if (e.key === 'Tab') {
        const l = [...(box.current?.querySelectorAll<HTMLElement>('button:not(:disabled), input') ?? [])];
        const i = l.indexOf(document.activeElement as HTMLElement);
        e.preventDefault();
        l[(i + (e.shiftKey ? -1 : 1) + l.length) % l.length]?.focus();
      }
    };
    const goBack = () => close(null);
    window.addEventListener('keydown', buttons, true);
    window.addEventListener('popstate', goBack, true);
    return () => {
      window.removeEventListener('keydown', buttons, true);
      window.removeEventListener('popstate', goBack, true);
    };
  }, [d]);
  if (!d) return null;
  return (
    <div className="overlay domanda" onMouseDown={(e) => e.target === e.currentTarget && close(null)}>
      <form
        ref={box}
        className="dialog"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="domanda-titolo"
        onSubmit={(e) => {
          e.preventDefault();
          close(d.field ? text.trim() || null : true);
        }}
      >
        <h2 id="domanda-titolo">{d.title}</h2>
        {d.text && <p>{d.text}</p>}
        {d.field && (
          <input
            className="input"
            data-primo
            inputMode="url"
            autoComplete="off"
            autoCapitalize="none"
            placeholder={d.field.placeholder}
            aria-label={d.title}
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        )}
        {d.choices && (
          <div className="domanda-scelte">
            {d.choices.map((s, i) => (
              <button type="button" key={i} data-primo={i === 0 ? '' : undefined} onClick={() => close(s.value)}>
                {s.icon}
                <span>
                  <b>{s.text}</b>
                  {s.note && <small>{s.note}</small>}
                </span>
              </button>
            ))}
          </div>
        )}
        <div className="domanda-piede">
          <button type="button" className="btn" data-primo={d.yes?.danger ? '' : undefined} onClick={() => close(null)}>
            {tr`Annulla`}
          </button>
          {d.yes && (
            <button
              type="submit"
              className={`btn ${d.yes.danger ? 'pieno-rosso' : 'primary'}`}
              data-primo={!d.yes.danger && !d.field ? '' : undefined}
            >
              {d.yes.text}
            </button>
          )}
        </div>
      </form>
    </div>
  );
}
