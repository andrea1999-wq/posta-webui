import { useQuery, useQueryClient } from '@tanstack/react-query';
import { ListX, Search, Trash2, X } from 'lucide-react';
import { useMemo, useState } from 'react';
import { confirm } from '../../core/dialogs';
import type { AccountView, SubscriptionSender, SubscriptionsResponse } from '../../../../shared/types';
import { api } from '../../core/api';
import { num, tr } from '../../core/language';
import { formatListDate } from '../../core/util';
import { Avatar } from '../../list/components/Avatar';

/** The server already sorts them by who writes most, and leaves out who was asked to stop: with `unsubscribedAt` they still write days later. */
export function chooseSenders(l: SubscriptionSender[], text: string, recent: boolean): SubscriptionSender[] {
  const t = text.trim().toLowerCase();
  const chosen = t ? l.filter((s) => s.address.includes(t) || s.name.toLowerCase().includes(t)) : l;
  return recent ? [...chosen].sort((a, b) => Date.parse(b.last) - Date.parse(a.last)) : chosen;
}

/** How far the first reading of the mailboxes has got, or null if finished. Later ones happen without showing. */
export function progress(m: SubscriptionsResponse['mailboxes']): string | null {
  const l = m.filter((x) => x.scanning && !x.complete);
  if (!l.length) return null;
  const [scanned, total] = [l.reduce((n, x) => n + x.scanned, 0), l.reduce((n, x) => n + x.total, 0)];
  return total ? tr`Leggo la posta in arrivo: ${num(scanned)} di ${num(total)}…` : tr`Leggo la posta in arrivo…`;
}

interface Props {
  accounts: Map<string, AccountView>;
  contactPhotos: boolean;
  onMailto: (mailto: string, accountId: string) => void;
  onShow: (s: SubscriptionSender) => void;
  onTrash: (s: SubscriptionSender) => Promise<void>;
  onToast: (text: string, error?: boolean) => void;
  onClose: () => void;
}

/** All newsletter and list senders: from here one unsubscribes and throws away what they sent. */
export function SubscriptionsDialog({ accounts, contactPhotos, onMailto, onShow, onTrash, onToast, onClose }: Props) {
  const qc = useQueryClient();
  const q = useQuery({
    queryKey: ['subscriptions'],
    queryFn: api.subscriptions,
    refetchInterval: (x) => (x.state.data?.mailboxes.some((m) => m.scanning) ? 1000 : false),
  });
  const [text, setText] = useState('');
  const [recent, setRecent] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const senders = useMemo(() => chooseSenders(q.data?.senders ?? [], text, recent), [q.data, text, recent]);
  const mailboxes = q.data?.mailboxes ?? [];
  const progressText = progress(mailboxes);

  const run = async (k: string, fn: () => Promise<void>) => {
    setBusy(k);
    try {
      await fn();
    } catch (err) {
      onToast((err as Error).message, true);
    } finally {
      await qc.invalidateQueries({ queryKey: ['subscriptions'] });
      setBusy(null);
    }
  };
  const unsubscribe = async (s: SubscriptionSender, k: string) => {
    if (s.unsubscribe?.kind !== 'clic' || !s.message) return;
    if (
      !(await confirm(
        tr`Chiedere a ${s.unsubscribe.host} di non mandarti più i messaggi di ${s.name || s.address}?`,
        tr`Chiedi`,
        { text: tr`Chi li manda saprà che l’indirizzo è in uso. Se è spam, meglio di no.` },
      ))
    )
      return;
    void run(k, async () => {
      await api.unsubscribe(s.message!);
      onToast(tr`Richiesta accettata. Può servire qualche giorno perché smettano.`);
    });
  };
  const notList = (s: SubscriptionSender, k: string) =>
    void run(k, async () => {
      await api.setCategory(s.address, 'notification', s.message ?? undefined);
      onToast(tr`Fatto: vale anche per i prossimi messaggi.`);
      await qc.invalidateQueries({ queryKey: ['messages'] });
    });
  const trash = async (s: SubscriptionSender, k: string) => {
    const who = s.name || s.address;
    const question =
      s.count === 1
        ? tr`Spostare nel cestino l’unica mail di ${who}?`
        : tr`Spostare nel cestino tutte le ${num(s.count)} mail di ${who}?`;
    const text =
      s.unsubscribe && !s.unsubscribedAt ? tr`Non ti disiscrive: se vuoi anche quello, fallo prima.` : undefined;
    if (await confirm(question, tr`Sposta nel cestino`, { text, danger: true })) void run(k, () => onTrash(s));
  };

  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog iscrizioni" role="dialog" aria-modal="true" aria-label={tr`Iscrizioni`}>
        <div className="dialog-head">
          <h2>{tr`Iscrizioni`}</h2>
          <button className="icon-btn" onClick={onClose} title={tr`Chiudi`}>
            <X size={17} />
          </button>
        </div>
        <div className="iscrizioni-filtri">
          <div className="search">
            <Search size={16} />
            <input
              className="input"
              type="search"
              placeholder={tr`Cerca un mittente`}
              aria-label={tr`Cerca un mittente`}
              value={text}
              onChange={(e) => setText(e.target.value)}
            />
          </div>
          <div className="tabs">
            <button className={recent ? '' : 'on'} aria-pressed={!recent} onClick={() => setRecent(false)}>
              {tr`Scrivono di più`}
            </button>
            <button className={recent ? 'on' : ''} aria-pressed={recent} onClick={() => setRecent(true)}>
              {tr`Più recenti`}
            </button>
          </div>
        </div>
        <div className="dialog-body">
          <div className="muted hint">
            {tr`Newsletter e liste nella posta in arrivo di chi ti ha scritto negli ultimi 3 mesi. Il cestino prende solo quelle: ordini, ricevute e altre mail dello stesso mittente restano, se non sono state mandate come lista.`}
          </div>
          {(progressText || q.isLoading) && (
            <div className="iscrizioni-stato" role="status">
              <div className="spinner" /> {progressText ?? tr`Leggo la posta in arrivo…`}
            </div>
          )}
          {q.error && <div className="error-text">{(q.error as Error).message}</div>}
          {mailboxes.map((m) =>
            m.error ? (
              <div className="error-text" key={m.accountId}>
                {accounts.get(m.accountId)?.name ?? tr`Casella`}: {m.error}
              </div>
            ) : m.limited ? (
              <div className="muted hint" key={m.accountId}>
                {tr`${accounts.get(m.accountId)?.name ?? tr`Casella`}: guardati solo i ${num(m.total)} messaggi più recenti.`}
              </div>
            ) : null,
          )}
          {q.data && !progressText && senders.length === 0 && (
            <div className="muted">
              {text ? tr`Nessun mittente con questo nome.` : tr`Nessuna newsletter in arrivo.`}
            </div>
          )}
          {senders.map((s) => {
            const k = `${s.accountId} ${s.address}`;
            const mailbox = accounts.get(s.accountId);
            const whole = !!mailboxes.find((m) => m.accountId === s.accountId)?.complete;
            return (
              <div className="iscrizione" key={k}>
                <button className="iscrizione-chi" onClick={() => onShow(s)} title={tr`Vedi le sue mail`}>
                  <Avatar address={{ name: s.name, address: s.address }} photos={contactPhotos} />
                  <span className="grow">
                    <span className="outbox-subject">{s.name || s.address}</span>
                    {s.name && <span className="sub">{s.address}</span>}
                    <span className="sub">
                      {s.count === 1
                        ? tr`Una mail · ${formatListDate(s.last)}`
                        : tr`${num(s.count)} mail · ultima ${formatListDate(s.last)}`}
                      {accounts.size > 1 && mailbox && (
                        <>
                          {' · '}
                          <span className="dot" style={{ background: mailbox.color }} /> {mailbox.name}
                        </>
                      )}
                    </span>
                    {s.unsubscribedAt && (
                      <span className="sub error-text">{tr`Scrive ancora, dopo la richiesta del ${formatListDate(s.unsubscribedAt)}`}</span>
                    )}
                  </span>
                </button>
                <div className="iscrizione-azioni">
                  {!s.unsubscribe ? (
                    <span
                      className="muted"
                      title={tr`Le sue mail non dicono come disiscriversi`}
                    >{tr`Non lo permette`}</span>
                  ) : s.unsubscribe.kind === 'pagina' ? (
                    <a
                      className="btn"
                      href={s.unsubscribe.url}
                      target="_blank"
                      rel="noopener noreferrer nofollow"
                      title={tr`Apre ${s.unsubscribe.host}`}
                    >
                      {tr`Sul sito`}
                    </a>
                  ) : (
                    <button
                      className="btn"
                      disabled={busy !== null}
                      title={s.unsubscribe.kind === 'mail' ? tr`Prepara il messaggio da spedire` : undefined}
                      onClick={() =>
                        s.unsubscribe?.kind === 'mail' ? onMailto(s.unsubscribe.mailto, s.accountId) : unsubscribe(s, k)
                      }
                    >
                      {tr`Disiscriviti`}
                    </button>
                  )}
                  <button
                    className="icon-btn"
                    disabled={busy !== null}
                    title={tr`Non è una newsletter`}
                    aria-label={tr`Non è una newsletter`}
                    onClick={() => notList(s, k)}
                  >
                    <ListX size={16} />
                  </button>
                  <button
                    className="icon-btn"
                    disabled={busy !== null || !whole}
                    title={whole ? tr`Tutte le sue mail nel cestino` : tr`Prima finisco di leggere la casella`}
                    aria-label={tr`Nel cestino le mail di ${s.name || s.address}`}
                    onClick={() => trash(s, k)}
                  >
                    {busy === k ? <div className="spinner" /> : <Trash2 size={16} />}
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
