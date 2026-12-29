import { useQueryClient } from '@tanstack/react-query';
import { useCallback, useEffect, useState } from 'react';
import type { AccountView, AutosaveInfo, MessageDetail, MessageRef, OutboxItem, SendResult, TrackedMessage } from '../../../shared/types';
import { api, ApiError, type MailboxSel } from '../core/api';
import { type ComposerInit } from '../writing/components/Composer';
import { conLeFoto } from '../writing/inlineImages';
import { type ReplyKind } from '../reading/components/Reader';
import { useAccounts, useMe, useToasts } from '../core/hooks';
import { PENDING_MAILTO_KEY, parseMailto, takeMailtoParam } from '../writing/mailto';
import { blankComposer, composerFor, composerForMailto } from '../writing/replies';
import { useRouter } from '../core/router';
import { notificationTarget } from '../core/push';
import { HOME, type UsoUnica, parseLocation, type Route } from '../core/routing';
import { conferma } from '../core/dialogs';
import { tr } from '../core/language';
import { formatSnoozeTime } from '../list/snooze';
import type { Dispatch, RefObject, SetStateAction } from 'react';

interface Ctx {
  me: ReturnType<typeof useMe>;
  loggedIn: boolean;
  accountsQ: ReturnType<typeof useAccounts>;
  accounts: AccountView[];
  accountMap: Map<string, AccountView>;
  effectiveSel: MailboxSel;
  firma: (accountId: string, kind: 'fresh' | 'reply') => string;
  composer: ComposerInit | null;
  setComposer: Dispatch<SetStateAction<ComposerInit | null>>;
  setComposeId: Dispatch<SetStateAction<number>>;
  composerRef: RefObject<ComposerInit | null>;
  composerDirty: RefObject<boolean>;
  scartaScrittura: RefObject<() => void>;
  composeNavs: RefObject<number>;
  overlay: string | undefined;
  openOverlay: ReturnType<typeof useRouter>['openOverlay'];
  closeOverlay: ReturnType<typeof useRouter>['closeOverlay'];
  clearOverlay: ReturnType<typeof useRouter>['clearOverlay'];
  go: (r: Route, replace?: boolean) => void;
  suaCartella: (accountId: string, uso: UsoUnica) => string | undefined;
  inPartenza: RefObject<Map<string, number>>;
  viaConto: (id: string) => boolean;
  push: ReturnType<typeof useToasts>['push'];
}

/** Writing: opening the composer, taking up what was left halfway, stopping what is leaving. */
export function useWriting({ me, loggedIn, accountsQ, accounts, accountMap, effectiveSel, firma, composer, setComposer, setComposeId, composerRef, composerDirty, scartaScrittura, composeNavs, overlay, openOverlay, closeOverlay, clearOverlay, go, suaCartella, inPartenza, viaConto, push }: Ctx) {
  const qc = useQueryClient();
  const startCompose = useCallback(
    (init: ComposerInit) => {
      setComposer(init);
      setComposeId((n) => n + 1);
      composerDirty.current = false;
      composeNavs.current = 0;
      openOverlay('compose');
    },
    [openOverlay],
  );
  const compose = () => {
    const account = (effectiveSel.accountId && accountMap.get(effectiveSel.accountId)) || accounts[0];
    if (account) startCompose(blankComposer(account, firma(account.id, 'fresh')));
  };
  /** Compose from a mailto: link, from the mailbox it came from, the current one or the first one. */
  const composeMailto = useCallback(
    async (mailto: string, casella?: string) => {
      const fields = parseMailto(mailto);
      const account = (casella && accountMap.get(casella)) || (effectiveSel.accountId && accountMap.get(effectiveSel.accountId)) || accounts[0];
      if (!fields || !account) return;
      if (composerRef.current && composerDirty.current && !(await conferma(tr`Buttare il messaggio che stai scrivendo?`, tr`Butta via`, { pericolo: true }))) return;
      if (composerRef.current) scartaScrittura.current();
      startCompose(composerForMailto(fields, account, firma(account.id, 'fresh')));
    },
    [effectiveSel.accountId, accountMap, accounts, startCompose, firma],
  );
  // Opened for a mailto: link (see main.tsx): compose once signed in and there is an account.
  useEffect(() => {
    if (!loggedIn || !accountsQ.isSuccess || accounts.length === 0) return;
    const pending = sessionStorage.getItem(PENDING_MAILTO_KEY);
    if (!pending) return;
    sessionStorage.removeItem(PENDING_MAILTO_KEY);
    void composeMailto(pending);
  }, [loggedIn, accountsQ.isSuccess, accounts.length, composeMailto]);
  /** The very message; its subject is only searched for when the mailbox doesn't find it (some servers change the Message-ID). */
  const showTracked = async (m: TrackedMessage) => {
    try {
      const u = new URL((await api.trackedPage(m)).url, window.location.origin);
      go(parseLocation(u.pathname, u.search));
    } catch {
      go({ ...HOME, accountId: m.accountId, folder: suaCartella(m.accountId, 'sent') ?? 'Sent', q: m.subject ?? '' });
    }
  };

  // The apps have no new tabs: an address tapped in a message opens the composer here.
  useEffect(() => {
    const fromApp = (e: Event) => {
      const target = notificationTarget((e as CustomEvent).detail, window.location.origin);
      const m = target && takeMailtoParam(new URL(target, window.location.origin).search);
      if (!m) return;
      e.preventDefault();
      if (m.mailto) void composeMailto(m.mailto);
    };
    window.addEventListener('posta-apri', fromApp);
    return () => window.removeEventListener('posta-apri', fromApp);
  }, [composeMailto]);
  const reply = useCallback(
    (kind: ReplyKind, d: MessageDetail) => {
      const account = accountMap.get(d.accountId);
      if (account) startCompose(composerFor(kind, d, account, firma(account.id, 'reply')));
    },
    [accountMap, startCompose, firma],
  );

  // Messages left halfway when the window closed suddenly: offered at opening, one at a time.
  const [rimasti, setRimasti] = useState<AutosaveInfo[]>([]);
  const aMeta = rimasti[0];
  useEffect(() => {
    if (loggedIn) api.autosaves().then(setRimasti, () => {});
    // Session ended while writing: after signing in the text is recovered from the autosave.
    else setComposer(null);
  }, [loggedIn]);
  const togliRimasto = (x: AutosaveInfo) => setRimasti((l) => l.filter((y) => y.id !== x.id));
  const riprendi = async (x: AutosaveInfo) => {
    try {
      const { files, ...m } = await api.autosave(x.id);
      const account = accountMap.get(m.accountId) ?? accounts[0];
      if (!account) return;
      startCompose({ ...m, accountId: account.id, autosave: x.id });
      if (files.length) push(tr`Allegati da rimettere: ${files.join(', ')}`, false, undefined, 12_000);
      togliRimasto(x);
    } catch (err) {
      if (err instanceof ApiError && err.status === 404) togliRimasto(x);
      push((err as Error).message, true);
    }
  };
  const eliminaAMeta = async (x: AutosaveInfo) => {
    if (!(await conferma(tr`Eliminare questo messaggio non finito?`, tr`Elimina`, { pericolo: true }))) return;
    await api.deleteAutosave(x.id).then(() => togliRimasto(x), (err: Error) => push(err.message, true));
  };

  /** Close the composer from its own UI without leaving a dead history entry. */
  const closeComposer = () => {
    setComposer(null);
    if (overlay === 'compose') {
      if (composeNavs.current === 0) closeOverlay('compose');
      else clearOverlay();
    }
  };

  const refreshMail = useCallback(() => {
    void qc.invalidateQueries({ queryKey: ['messages'] });
    void qc.invalidateQueries({ queryKey: ['folders'] });
  }, [qc]);

  /** Operation on the outbox: if the message left meanwhile, we say so. */
  const outboxAction = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
    } catch (err) {
      push((err as Error).message, true);
    }
    await qc.invalidateQueries({ queryKey: ['outbox'] });
  };
  /** Stops a send and reopens the message, which has gone back to Drafts. */
  const backToDraft = (id: string, accountId: string, answering: MessageRef | null) =>
    outboxAction(async () => {
      const { draft } = await api.cancelSend(id);
      viaConto(id);
      refreshMail();
      const account = accountMap.get(accountId);
      if (!draft || !account || (composerRef.current && composerDirty.current)) return void push(tr`Invio annullato: il messaggio è in Bozze.`);
      const d = await conLeFoto(qc, await api.message(draft, 'block'));
      startCompose({ ...composerFor('editDraft', d, account), answering });
      push(tr`Invio annullato`);
    });
  const onSent = (res: SendResult, answering: MessageRef | null, allegati: string) => {
    refreshMail();
    const q = res.queued;
    if (!q) return push([res.warning ? tr`Inviato. ${res.warning}` : tr`Inviato`, allegati].filter(Boolean).join(' · '), !!res.warning);
    void qc.invalidateQueries({ queryKey: ['outbox'] });
    const from = composer?.accountId;
    const undo = () => {
      const item = qc.getQueryData<OutboxItem[]>(['outbox'])?.find((i) => i.id === q.id);
      void backToDraft(q.id, item?.accountId ?? from ?? accounts[0]!.id, answering);
    };
    if (q.scheduled) push([tr`Parte ${formatSnoozeTime(q.sendAt)}`, allegati].filter(Boolean).join(' · '), false, { label: tr`Annulla§disfa`, run: undo });
    else {
      // Never more than the chosen wait, even if the device's clock is behind.
      const ms = Math.min(Math.max(1000, new Date(q.sendAt).getTime() - Date.now()), me.data!.preferences.undoSendSeconds * 1000);
      inPartenza.current.set(q.id, push(allegati, false, { label: tr`Annulla§disfa`, run: undo }, ms, Date.now() + ms, { label: tr`Invia ora`, run: () => void outboxAction(() => api.sendNow(q.id)) }));
    }
  };

  return { compose, composeMailto, showTracked, reply, aMeta, riprendi, eliminaAMeta, closeComposer, refreshMail, outboxAction, backToDraft, onSent };
}
