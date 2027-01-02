import { Check, Copy, KeyRound, MailX, ShieldAlert } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { confirm } from '../../core/dialogs';
import type { MessageRef, Unsubscribe } from '../../../../shared/types';
import { api } from '../../core/api';
import { linkify } from '../../writing/mailto';
import { tr } from '../../core/language';

/** The spinner shown while a message loads, with a word of explanation if it takes a while. */
export function LoadingMessage({ slow }: { slow: boolean }) {
  return (
    <div className="center loading-message">
      <div className="spinner" />
      {slow && (
        <div className="muted">{tr`Ancora un momento… il server di posta è lento a mandare questo messaggio.`}</div>
      )}
    </div>
  );
}

/**
 * Plain-text body: React escapes everything; only http(s) URLs, mailto: links and email addresses
 * become links. Email links open the composer here instead of another mail program.
 */
export function TextBody({ text, onMailto }: { text: string; onMailto: (mailto: string) => void }) {
  const lines = text.replace(/\r\n/g, '\n').split('\n');
  return (
    <div className="msg-text">
      {lines.map((line, i) => {
        const parts: ReactNode[] = linkify(line).map((p, j) =>
          typeof p === 'string' ? (
            p
          ) : p.mailto ? (
            <a
              key={j}
              href={p.href}
              onClick={(e) => {
                e.preventDefault();
                onMailto(p.href);
              }}
            >
              {p.text}
            </a>
          ) : (
            <a key={j} href={p.href} target="_blank" rel="noopener noreferrer nofollow">
              {p.text}
            </a>
          ),
        );
        return (
          <span key={i} className={/^\s*>/.test(line) ? 'quote' : undefined}>
            {parts}
            {'\n'}
          </span>
        );
      })}
    </div>
  );
}

/** The one-time code found in the message, to copy without selecting it. */
export function Code({ code }: { code: string }) {
  const [done, setDone] = useState(false);
  return (
    <div className="notice">
      <KeyRound size={16} />
      <span className="grow">
        {tr`Codice monouso`} <b className="codice">{code}</b>
      </span>
      <button className="btn" onClick={() => void navigator.clipboard?.writeText(code).then(() => setDone(true))}>
        {done ? <Check size={15} /> : <Copy size={15} />} {done ? tr`Copiato` : tr`Copia`}
      </button>
    </div>
  );
}

/** Unsubscribing from a newsletter, the way its sender planned it. Without a yes nothing leaves. */
export function Disiscrivi({
  msgRef,
  how,
  forged,
  already,
  onMailto,
  onDone,
  onNotList,
}: {
  msgRef: MessageRef;
  /** Missing if the sender gives no way to leave: then it only says what the message is. */ how?: Unsubscribe;
  /** The sender check failed: say so before asking. */ forged?: boolean;
  /** Already done, now or another time. */ already?: boolean;
  onDone?: () => void;
  onMailto: (mailto: string) => void;
  onNotList?: () => void;
}) {
  const [state, setState] = useState<'' | 'chiede' | 'fatto' | { error: string }>('');
  const ask = async () => {
    if (
      !(await confirm(
        tr`Chiedere a ${how?.kind === 'clic' ? how.host : ''} di non mandarti più questi messaggi?`,
        tr`Chiedi`,
        {
          text: forged
            ? tr`Il mittente potrebbe essere falso. Se non lo conosci, la richiesta conferma solo che il tuo indirizzo è in uso.`
            : tr`Chi li manda saprà che li hai aperti. Se è spam, meglio di no.`,
        },
      ))
    )
      return;
    setState('chiede');
    api.unsubscribe(msgRef, forged).then(
      () => {
        setState('fatto');
        onDone?.();
      },
      (e: Error) => setState({ error: e.message }),
    );
  };
  if (already || state === 'fatto')
    return (
      <div className="notice">
        <Check size={16} />
        <span
          className="grow"
          title={tr`Può servire qualche giorno perché smettano.`}
        >{tr`È una newsletter: ti sei già disiscritto.`}</span>
      </div>
    );
  return (
    <div className="notice">
      <MailX size={16} />
      <span className={`grow ${typeof state === 'object' ? 'error-text' : ''}`}>
        {typeof state === 'object'
          ? state.error
          : forged
            ? tr`È una newsletter, ma il mittente potrebbe essere falso. Disiscriviti solo se lo conosci.`
            : tr`È una newsletter o una lista.`}
      </span>
      <span className="notice-tasti">
        {!how ? null : how.kind === 'pagina' ? (
          <a
            className="btn"
            href={how.url}
            target="_blank"
            rel="noopener noreferrer nofollow"
            title={tr`Apre ${how.host}`}
          >
            {tr`Disiscriviti sul sito`}
          </a>
        ) : (
          <button
            className="btn"
            disabled={state === 'chiede'}
            title={how.kind === 'mail' ? tr`Prepara il messaggio da spedire` : undefined}
            onClick={() => (how.kind === 'mail' ? onMailto(how.mailto) : ask())}
          >
            {state === 'chiede' ? tr`Chiedo…` : tr`Disiscriviti`}
          </button>
        )}
        {onNotList && (
          <button className="btn ghost" onClick={onNotList} title={tr`Vale per tutte le mail di questo mittente`}>
            {tr`Non è una newsletter`}
          </button>
        )}
      </span>
    </div>
  );
}

/** The message looks like spam: why, and what to do about it. */
export function LooksLikeSpam({
  reasons,
  onSpam,
  onNotSpam,
}: {
  reasons: string[];
  onSpam?: () => void;
  onNotSpam: () => Promise<void>;
}) {
  const [wait, setWait] = useState(false);
  return (
    <div className="notice spam">
      <ShieldAlert size={16} />
      <span className="grow">
        <b>{tr`Sembra spam.`}</b> {reasons.join(' ')}
      </span>
      {onSpam && (
        <button className="btn" onClick={onSpam}>
          {tr`È spam`}
        </button>
      )}
      <button
        className="btn"
        disabled={wait}
        onClick={() => {
          setWait(true);
          void onNotSpam().finally(() => setWait(false));
        }}
      >
        {tr`Non è spam`}
      </button>
    </div>
  );
}
