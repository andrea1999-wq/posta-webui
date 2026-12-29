import { Check, Copy, KeyRound, MailX, ShieldAlert } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { conferma } from '../../core/dialogs';
import type { MessageRef, Unsubscribe } from '../../../../shared/types';
import { api } from '../../core/api';
import { linkify } from '../../writing/mailto';
import { tr } from '../../core/language';

/** The spinner shown while a message loads, with a word of explanation if it takes a while. */
export function LoadingMessage({ slow }: { slow: boolean }) {
  return (
    <div className="center loading-message">
      <div className="spinner" />
      {slow && <div className="muted">{tr`Ancora un momento… il server di posta è lento a mandare questo messaggio.`}</div>}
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
export function Codice({ codice }: { codice: string }) {
  const [fatto, setFatto] = useState(false);
  return (
    <div className="notice">
      <KeyRound size={16} />
      <span className="grow">
        {tr`Codice monouso`} <b className="codice">{codice}</b>
      </span>
      <button className="btn" onClick={() => void navigator.clipboard?.writeText(codice).then(() => setFatto(true))}>
        {fatto ? <Check size={15} /> : <Copy size={15} />} {fatto ? tr`Copiato` : tr`Copia`}
      </button>
    </div>
  );
}

/** Unsubscribing from a newsletter, the way its sender planned it. Without a yes nothing leaves. */
export function Disiscrivi({ msgRef, come, falso, gia, onMailto, onFatto, onNonLista }: { msgRef: MessageRef; come: Unsubscribe; /** The sender check failed: say so before asking. */ falso?: boolean; /** Already done, now or another time. */ gia?: boolean; onFatto?: () => void; onMailto: (mailto: string) => void; onNonLista?: () => void }) {
  const [stato, setStato] = useState<'' | 'chiede' | 'fatto' | { errore: string }>('');
  const chiedi = async () => {
    if (!(await conferma(tr`Chiedere a ${come.kind === 'clic' ? come.host : ''} di non mandarti più questi messaggi?`, tr`Chiedi`, { testo: falso ? tr`Il mittente potrebbe essere falso. Se non lo conosci, la richiesta conferma solo che il tuo indirizzo è in uso.` : tr`Chi li manda saprà che li hai aperti. Se è spam, meglio di no.` }))) return;
    setStato('chiede');
    api.unsubscribe(msgRef, falso).then(
      () => {
        setStato('fatto');
        onFatto?.();
      },
      (e: Error) => setStato({ errore: e.message }),
    );
  };
  if (gia || stato === 'fatto')
    return (
      <div className="notice">
        <Check size={16} />
        <span className="grow" title={tr`Può servire qualche giorno perché smettano.`}>{tr`È una newsletter: ti sei già disiscritto.`}</span>
      </div>
    );
  return (
    <div className="notice">
      <MailX size={16} />
      <span className={`grow ${typeof stato === 'object' ? 'error-text' : ''}`}>{typeof stato === 'object' ? stato.errore : falso ? tr`È una newsletter, ma il mittente potrebbe essere falso. Disiscriviti solo se lo conosci.` : tr`È una newsletter o una lista.`}</span>
      <span className="notice-tasti">
      {come.kind === 'pagina' ? (
        <a className="btn" href={come.url} target="_blank" rel="noopener noreferrer nofollow" title={tr`Apre ${come.host}`}>
          {tr`Disiscriviti sul sito`}
        </a>
      ) : (
        <button className="btn" disabled={stato === 'chiede'} title={come.kind === 'mail' ? tr`Prepara il messaggio da spedire` : undefined} onClick={() => (come.kind === 'mail' ? onMailto(come.mailto) : chiedi())}>
          {stato === 'chiede' ? tr`Chiedo…` : tr`Disiscriviti`}
        </button>
      )}
      {onNonLista && (
        <button className="btn ghost" onClick={onNonLista} title={tr`Vale per tutte le mail di questo mittente`}>
          {tr`Non è una newsletter`}
        </button>
      )}
      </span>
    </div>
  );
}

/** The message looks like spam: why, and what to do about it. */
export function SembraSpam({ motivi, onSpam, onNotSpam }: { motivi: string[]; onSpam?: () => void; onNotSpam: () => Promise<void> }) {
  const [attesa, setAttesa] = useState(false);
  return (
    <div className="notice spam">
      <ShieldAlert size={16} />
      <span className="grow">
        <b>{tr`Sembra spam.`}</b> {motivi.join(' ')}
      </span>
      {onSpam && (
        <button className="btn" onClick={onSpam}>
          {tr`È spam`}
        </button>
      )}
      <button className="btn" disabled={attesa} onClick={() => { setAttesa(true); void onNotSpam().finally(() => setAttesa(false)); }}>
        {tr`Non è spam`}
      </button>
    </div>
  );
}
