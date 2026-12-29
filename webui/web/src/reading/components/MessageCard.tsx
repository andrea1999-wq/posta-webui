import { useQuery, useQueryClient } from '@tanstack/react-query';
import { AlarmClock, Eye, EyeOff, ImageOff, Moon, Sun } from 'lucide-react';
import { useEffect, useMemo, useState, type MouseEvent as ReactMouse } from 'react';
import type { AccountView, MessageAction, MessageDetail, MessageRef, MessageSummary, SpecialUse, MessageCheck } from '../../../../shared/types';
import { api, ApiError } from '../../core/api';
import { aperture } from '../../writing/openings';
import type { ResolvedTheme } from '../../core/hooks';
import { displayName, formatFullDate, formatListDate, refKey } from '../../core/util';
import { Attachments } from './AttachmentViewer';
import { Avatar } from '../../list/components/Avatar';
import { CheckButton, CheckResult, chiediSeBloccato, daMostrare } from './MessageCheck';
import { MessageFrame } from './MessageFrame';
import { MessageMenu, type Comandi } from './MessageMenu';
import { Pixel } from './Pixel';
import { CasellaDi, Destinatari, Dettagli } from '../../writing/components/Recipients';
import { formatSnoozeTime } from '../../list/snooze';
import { fillInlineImages, htmlIntero, useInlineImages } from '../../writing/inlineImages';
import { tr } from '../../core/language';
import { esportaPdf, quantaPosta, stampa, type Stampabile } from '../print';
import { useAway } from '../../offline/connection';
import { Invites } from '../../calendar/components/Invites';
import { listedAttachments } from './AttachmentChip';
import { Codice, Disiscrivi, LoadingMessage, SembraSpam, TextBody } from './MessageParts';
import { pecOriginal } from '../pec';
import { PecMessage, PecNotice } from './PecMessage';
import { SLOW_LOAD_MS, retry, useTakingLong } from './Reader';

export const MIE: SpecialUse[] = ['sent', 'drafts'];

/** One message of the open conversation: just a summary line when collapsed. */
export function MessageCard({
  msgRef,
  summary,
  expanded,
  onToggle,
  account,
  multipleAccounts,
  theme,
  contactPhotos,
  busy,
  controlla,
  comandi,
  thread,
  posticipa,
  onAllowDomain,
  onPixel,
  onAction,
  onMailto,
  onSpam,
  onNotSpam,
  onNonLista,
  onGone,
}: {
  msgRef: MessageRef;
  summary?: MessageSummary;
  expanded: boolean;
  /** Present in a conversation of several messages: collapse/expand this one. */
  onToggle?: () => void;
  account: AccountView | undefined;
  multipleAccounts: boolean;
  theme: ResolvedTheme;
  contactPhotos: boolean;
  busy: boolean;
  /** Checked by itself when opened: not what the user wrote. */
  controlla: boolean;
  /** For the whole conversation, from any of its messages. */
  comandi: Comandi;
  /** The conversation's messages, oldest first, when there's more than one. */
  thread?: MessageRef[];
  posticipa?: number;
  onAllowDomain: (domain: string) => void;
  onPixel: (chi: string, si: boolean) => void;
  onAction: (refs: MessageRef[], action: MessageAction) => void;
  onMailto: (mailto: string) => void;
  /** Absent if the mailbox has no Spam folder. */
  onSpam?: () => void;
  onNotSpam: () => Promise<void>;
  /** This sender doesn't write newsletters. */
  onNonLista: (address: string) => void;
  /** Only for the open message: it is gone or its folder changed. */
  onGone?: (stale: boolean) => void;
}) {
  const qc = useQueryClient();
  const away = useAway();
  const [remote, setRemote] = useState<'auto' | 'load' | 'pixel'>('auto');
  const [modeOverride, setModeOverride] = useState<'dark' | 'paper' | null>(null);
  const [showText, setShowText] = useState(false);
  const [headOpen, setHeadOpen] = useState(false);
  /** The names, sender or recipients, open the addresses; in a conversation they must not fold the message. Whoever is selecting an address to copy it doesn't close them. */
  /** Worth saying only to whoever has more than one. */
  const sua = multipleAccounts ? account : undefined;
  const mostraIndirizzi = (e: ReactMouse) => {
    e.stopPropagation();
    if (window.getSelection()?.isCollapsed !== false) setHeadOpen((o) => !o);
  };
  /** Asked with the button; `avvisato`: the warning that came up by itself was closed. */
  const [checking, setChecking] = useState(false);
  const [avvisato, setAvvisato] = useState(false);
  const q = useQuery({
    queryKey: ['message', refKey(msgRef), remote],
    queryFn: () => api.message(msgRef, remote),
    enabled: expanded,
    staleTime: 5 * 60_000,
    retry,
  });
  const d = q.data;
  // After the message, so it isn't slowed down. Never repeated by itself: a message doesn't change.
  const check = useQuery({ queryKey: ['check', refKey(msgRef)], queryFn: () => api.checkMessage(msgRef), enabled: !away && (checking || (controlla && expanded && !!d)), staleTime: Infinity, retry: false, refetchOnWindowFocus: false, refetchOnReconnect: false });
  const mostra = daMostrare(checking, avvisato, check.data);
  /** The check may still be running: a virus is worth a short wait, but not a long one. */
  const permesso = async (nomi: string[]) => {
    if (check.isFetching) await Promise.race([check.refetch({ cancelRefetch: false }), new Promise((ok) => setTimeout(ok, 10_000))]);
    return chiediSeBloccato(qc.getQueryData<MessageCheck>(['check', refKey(msgRef)]), nomi);
  };
  const chiudiControllo = () => {
    setChecking(false);
    setAvvisato(true);
  };
  const images = useInlineImages(msgRef, d);
  const html = useMemo(() => (d?.html && d.partial ? fillInlineImages(d.html, images) : (d?.html ?? null)), [d?.html, d?.partial, images]);
  // Certified mail: the real message is attached to the provider's envelope, and is shown in its place.
  const original = d && pecOriginal(d);
  const [envelope, setEnvelope] = useState(false);
  const own = !original || envelope;
  const slow = useTakingLong(q.isLoading, SLOW_LOAD_MS);

  useEffect(() => {
    if (onGone && q.error instanceof ApiError && (q.error.stale || q.error.status === 404)) onGone(q.error.stale);
  }, [q.error, onGone]);

  /** As it is shown now: with or without images, HTML or text. */
  const daStampare = (m: MessageDetail): Stampabile => ({ ...m, html: showText ? null : html, attachments: listedAttachments(m, images) });
  const [carta, setCarta] = useState<{ fa?: string; errore?: string } | null>(null);
  const suCarta = async (pdf: boolean) => {
    if (!d || carta?.fa) return;
    const quanta = thread ? await quantaPosta(pdf ? tr`Che cosa vuoi esportare in PDF?` : tr`Che cosa vuoi stampare?`, thread.length) : 'una';
    if (!quanta) return;
    setCarta({ fa: pdf ? tr`Preparo il PDF…` : tr`Preparo la stampa…` });
    try {
      // Also for this one alone: a picture still loading would end up on paper as a spinner.
      const l = await Promise.all(
        (quanta === 'tutta' ? thread! : [msgRef]).map(async (r): Promise<Stampabile> => {
          const mia = refKey(r) === refKey(msgRef);
          const m = mia ? d : await qc.fetchQuery({ queryKey: ['message', refKey(r), 'auto'], queryFn: () => api.message(r, 'auto'), staleTime: 5 * 60_000 });
          const { html, stati } = await htmlIntero(qc, r, m);
          return { ...daStampare(m), html: mia && showText ? null : html, attachments: listedAttachments(m, stati) };
        }),
      );
      if (pdf) await esportaPdf(...l);
      else stampa(...l);
      setCarta(null);
    } catch (err) {
      setCarta({ errore: (err as Error).message });
    }
  };
  const aMe = sua && d?.to.some((a) => a.address.toLowerCase() === sua.email.toLowerCase());
  // Against the theme too: on white with a dark one, on dark with a light one.
  const mode = theme === 'light' ? (modeOverride === 'dark' ? 'dark' : 'light') : (modeOverride ?? 'dark');

  if (!expanded && summary) {
    const from = summary.from[0];
    return (
      <button className="msg-card msg-collapsed" onClick={onToggle} title={tr`Mostra questo messaggio`}>
        <Avatar address={from} small photos={contactPhotos} />
        <span className="msg-collapsed-from">{displayName(from) || tr`(mittente sconosciuto)`}</span>
        <span className="msg-collapsed-snippet">{summary.snippet}</span>
        <span className="msg-date">{formatListDate(summary.date)}</span>
      </button>
    );
  }

  return (
    <article className="msg-card">
      {q.isLoading && <LoadingMessage slow={slow} />}
      {q.error && !q.isFetching && (
        <div className="banner error">
          <span className="grow">{(q.error as Error).message}</span>
          <button className="btn" onClick={() => void q.refetch()}>
            {tr`Riprova`}
          </button>
        </div>
      )}
      {d && (
        <>
          {/* In a conversation, clicking the header folds the message away again. */}
          <div className={`msg-head ${headOpen ? 'open' : ''} ${onToggle ? 'foldable' : ''}`} onClick={onToggle}>
            <Avatar address={d.from[0]} photos={contactPhotos} />
            <div className="msg-meta">
              {/* On phones the addresses and recipients fold away; tapping the sender shows them. */}
              <div className="msg-from">
                <button
                  className="msg-from-toggle"
                  aria-expanded={headOpen}
                  title={tr`Mostra dettagli`}
                  onClick={mostraIndirizzi}
                >
                  {displayName(d.from[0]) || tr`(mittente sconosciuto)`}
                </button>{' '}
                {d.from[0]?.name && <span className="addr">&lt;{d.from[0].address}&gt;</span>}
              </div>
              <div className={`msg-to ${sua ? 'has-account' : ''}${aMe ? ' a-me' : ''}`} onClick={mostraIndirizzi}>
                <Destinatari to={d.to} cc={d.cc} bcc={d.bcc} />
                {sua && <CasellaDi c={sua} />}
              </div>
            </div>
            <div className="msg-date">
              <span className="desktop-only">{formatFullDate(d.date)}</span>
              <span className="mobile-only">{formatListDate(d.date)}</span>
            </div>
            <CheckButton
              check={check.data}
              open={mostra}
              onClick={(e) => {
                e.stopPropagation();
                if (mostra) chiudiControllo();
                else setChecking(true);
              }}
            />
            {d.html && !showText && (
              <button
                className="icon-btn check-btn"
                title={mode === 'dark' ? tr`Messaggio su sfondo bianco` : tr`Messaggio su sfondo scuro`}
                aria-label={mode === 'dark' ? tr`Messaggio su sfondo bianco` : tr`Messaggio su sfondo scuro`}
                onClick={(e) => {
                  e.stopPropagation();
                  setModeOverride(mode === 'dark' ? 'paper' : 'dark');
                }}
              >
                {mode === 'dark' ? <Sun size={17} /> : <Moon size={17} />}
              </button>
            )}
            <Pixel d={d} busy={busy} onOra={() => setRemote('pixel')} onPermetti={onPixel} />
            <MessageMenu comandi={comandi} posticipa={posticipa} testo={showText} onTesto={d.html && d.text ? setShowText : undefined} onStampa={() => void suCarta(false)} onPdf={() => void suCarta(true)} />
          </div>
          {headOpen && <Dettagli from={d.from} to={d.to} cc={d.cc} bcc={d.bcc} data={formatFullDate(d.date)} casella={sua} />}

          {carta && (
            <div className="notice" role="status">
              {carta.fa && <div className="spinner" />}
              <span className="grow">{carta.fa ?? carta.errore}</span>
              {carta.errore && (
                <button type="button" className="link-btn" onClick={() => setCarta(null)}>
                  {tr`Chiudi`}
                </button>
              )}
            </div>
          )}
          {mostra && <CheckResult check={check.data} loading={check.isFetching} error={check.error as Error | null} onClose={chiudiControllo} onRetry={() => void check.refetch()} />}

          {d.snoozedUntil && (
            <div className="notice">
              <AlarmClock size={16} />
              <span className="grow">
                {tr`Posticipato: torna nella posta in arrivo ${formatSnoozeTime(d.snoozedUntil)}.`}
              </span>
              <button className="btn" onClick={() => onAction([msgRef], { type: 'unsnooze' })}>
                {tr`Riporta ora`}
              </button>
            </div>
          )}

          {d.pec && <PecNotice pec={d.pec} open={envelope} onEnvelope={original && (() => setEnvelope((x) => !x))} />}
          {original && <PecMessage msgRef={msgRef} d={d} original={original} theme={theme} onMailto={onMailto} permesso={permesso} />}
          {own && d.html && d.remoteContentBlocked > 0 && !d.remoteContentLoaded ? (
            <div className="notice">
              <ImageOff size={16} />
              <span className="grow">
                {d.allowlistSkipped === 'dmarc-fail' && d.senderDomain
                  ? tr`Attenzione: il controllo del mittente (DMARC) per ${d.senderDomain.display} è fallito. Immagini bloccate.`
                  : tr`Contenuti esterni bloccati (${d.remoteContentBlocked}) per proteggere la tua privacy.`}
              </span>
              <button className="btn" onClick={() => setRemote('load')}>
                {tr`Mostra immagini`}
              </button>
              {d.senderDomain && !d.allowlistSkipped && (
                <button
                  className="btn ghost"
                  disabled={busy}
                  title={tr`Mostra sempre le immagini di questo dominio e dei suoi sottodomini`}
                  onClick={() => onAllowDomain(d.senderDomain!.domain)}
                >
                  {tr`Sempre da ${d.senderDomain.display}`}
                </button>
              )}
            </div>
          ) : null}

          {d.spam && <SembraSpam motivi={d.spam} onSpam={onSpam} onNotSpam={onNotSpam} />}
          {d.reads && (
            <div className="notice">
              {d.reads.opens ? <Eye size={16} /> : <EyeOff size={16} />}
              <span className="grow">{aperture(d.reads, d.to.length + d.cc.length + d.bcc.length > 1)}</span>
            </div>
          )}

          {d.unsubscribe && <Disiscrivi msgRef={msgRef} come={d.unsubscribe} falso={d.unsubscribeForged} gia={!!d.unsubscribedAt} onFatto={() => void Promise.all([['message'], ['subscriptions']].map((queryKey) => qc.invalidateQueries({ queryKey })))} onMailto={onMailto} onNonLista={d.from[0] && (() => onNonLista(d.from[0]!.address))} />}
          {d.code && <Codice codice={d.code} />}

          <Invites msgRef={msgRef} list={d.attachments} />
          {own && <Attachments permesso={permesso} msgRef={msgRef} list={listedAttachments(d, images)} subject={d.subject} theme={theme} onMailto={onMailto} />}

          {!own ? null : html && !showText ? (
            <div className={`msg-frame-wrap ${mode === 'paper' ? 'paper' : mode === 'dark' && theme === 'light' ? 'notte' : ''}`}>
              <MessageFrame html={html} css={d.css} mode={mode} designed={d.htmlStyle === 'designed'} themeKey={theme} coda={90} />
            </div>
          ) : (
            <TextBody text={d.text ?? ''} onMailto={onMailto} />
          )}
        </>
      )}
    </article>
  );
}
