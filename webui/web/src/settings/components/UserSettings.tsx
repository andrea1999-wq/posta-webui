import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
  ChevronDown,
  Crown,
  HardDrive,
  Inbox,
  KeyRound,
  Mail,
  Send,
  ShieldCheck,
  SlidersHorizontal,
  Trash2,
  UserMinus,
  UserPlus,
  X,
} from 'lucide-react';
import { useRef, useState, type CSSProperties, type ReactNode } from 'react';
import type { ServerRole, ServerUser, ServerUsers, UserLimits } from '../../../../shared/types';
import { api } from '../../core/api';
import { NOW, tr } from '../../core/language';
import { avatarColor, initials, LANGUAGE } from '../../core/util';
import { ToCopy } from './AssistantSettings';

const day = (iso: string) => new Date(iso).toLocaleString(LANGUAGE, { day: 'numeric', month: 'short', ...NOW });
const LEAVE_MS = 260;

type EventEntry = keyof UserLimits;
const ITEMS: { id: EventEntry; name: string; description: string; icon: ReactNode; max: number }[] = [
  {
    id: 'accounts',
    name: tr`Caselle collegate`,
    description: tr`Ogni casella tiene aperti dei collegamenti sul server.`,
    icon: <Inbox size={15} />,
    max: 50,
  },
  {
    id: 'sends',
    name: tr`Messaggi al giorno`,
    description: tr`Quanti ne può spedire in un giorno, con tutte le sue caselle.`,
    icon: <Send size={15} />,
    max: 100000,
  },
  {
    id: 'cache',
    name: tr`Spazio (MB)`,
    description: tr`Le mail tenute pronte sul server, per aprirle subito. Oltre, le più vecchie si riprendono dalla casella.`,
    icon: <HardDrive size={15} />,
    max: 100000,
  },
];
export const used = (u: Pick<ServerUser, 'accounts' | 'sends' | 'cache'>, v: EventEntry) =>
  v === 'cache' ? Math.round(u.cache / 104857.6) / 10 : u[v];
/** From 0 to 100; null: there's no limit. */
export const share = (n: number, limit: number | null | undefined) =>
  limit ? Math.min(100, Math.round((n / limit) * 100)) : null;

/** What each one may do to another: the same rules as the server (`managed_user` in users.rs). */
export function actions(
  mine: ServerRole,
  u: Pick<ServerUser, 'role' | 'me'>,
): ('limits' | 'manager' | 'owner' | 'reset' | 'delete')[] {
  if (u.me || u.role === 'owner' || (mine !== 'owner' && u.role !== 'user')) return [];
  return mine === 'owner' ? ['limits', 'manager', 'owner', 'reset', 'delete'] : ['limits', 'reset', 'delete'];
}

const ROLES: Record<ServerRole, { name: string; icon: ReactNode }> = {
  owner: { name: tr`Proprietario`, icon: <Crown size={12} /> },
  manager: { name: tr`Gestore`, icon: <ShieldCheck size={12} /> },
  user: { name: '', icon: null },
};

function UsageBar({ v, u }: { v: (typeof ITEMS)[number]; u: ServerUser }) {
  const n = used(u, v.id);
  const limit = u.limits[v.id];
  const q = share(n, limit);
  return (
    <span
      className={`misura ${q !== null && q >= 100 ? 'piena' : q !== null && q >= 80 ? 'quasi' : ''}`}
      title={v.name}
    >
      <span className="misura-testo">
        {v.icon}
        <b>{n.toLocaleString(LANGUAGE)}</b>
        <span>/ {limit ? limit.toLocaleString(LANGUAGE) : '∞'}</span>
        <span className="sr-only">{v.name}</span>
      </span>
      <span className="misura-barra">
        <i style={{ width: `${q ?? 0}%` }} />
      </span>
    </span>
  );
}

/** Like everyone else, a number, or as much as they like. `defaults` null: these are the limits of everyone else. */
export function Limits({
  values,
  defaults,
  save,
  close,
}: {
  values: UserLimits;
  defaults: UserLimits | null;
  save: (l: UserLimits) => Promise<unknown>;
  close?: () => void;
}) {
  const [l, setL] = useState(values);
  const put = (v: EventEntry, n: number | null) => setL({ ...l, [v]: n });
  const changed = ITEMS.some((v) => l[v.id] !== values[v.id]);
  return (
    <form
      className="limiti"
      onSubmit={(e) => {
        e.preventDefault();
        void save(l);
      }}
    >
      {ITEMS.map((v) => {
        const n = l[v.id];
        const how = n === null ? 'serie' : n === 0 ? 'libero' : 'numero';
        const number = () =>
          put(v.id, n || defaults?.[v.id] || values[v.id] || { accounts: 5, sends: 200, cache: 50 }[v.id]);
        return (
          <div className="limite" key={v.id}>
            <span className="label">
              {v.icon} {v.name}
            </span>
            <span className="limite-scelta">
              <span className="segmented" role="group" aria-label={v.name}>
                {defaults && (
                  <button
                    type="button"
                    className={how === 'serie' ? 'on' : ''}
                    aria-pressed={how === 'serie'}
                    onClick={() => put(v.id, null)}
                  >
                    {tr`Come tutti`} ({defaults[v.id] || '∞'})
                  </button>
                )}
                <button
                  type="button"
                  className={how === 'numero' ? 'on' : ''}
                  aria-pressed={how === 'numero'}
                  onClick={number}
                >{tr`Al massimo`}</button>
                <button
                  type="button"
                  className={how === 'libero' ? 'on' : ''}
                  aria-pressed={how === 'libero'}
                  onClick={() => put(v.id, 0)}
                >{tr`Senza limite`}</button>
              </span>
              {how === 'numero' && (
                <input
                  className="input"
                  type="number"
                  inputMode="numeric"
                  min={1}
                  max={v.max}
                  required
                  aria-label={v.name}
                  value={n || ''}
                  onChange={(e) => put(v.id, Math.max(1, Math.min(v.max, Math.round(Number(e.target.value)) || 1)))}
                />
              )}
            </span>
            <span className="hint">{v.description}</span>
          </div>
        );
      })}
      <div className="form-actions">
        {close && <button type="button" className="btn ghost" onClick={close}>{tr`Annulla`}</button>}
        <button type="submit" className="btn sezione" disabled={!changed}>{tr`Salva i limiti`}</button>
      </div>
    </form>
  );
}

type WhatToDo = 'manager' | 'owner' | 'reset' | 'delete';
/** The question before doing something to a user, with what will happen and one's own password. */
function Confirmation({
  u,
  what,
  perform,
  close,
  busy,
}: {
  u: ServerUser;
  what: WhatToDo;
  perform: (password: string) => void;
  close: () => void;
  busy: boolean;
}) {
  const [password, setPassword] = useState('');
  const removes = u.role === 'manager';
  const [title, text, button] = {
    manager: removes
      ? [
          tr`Togliere la gestione a ${u.name}?`,
          tr`Resta un utente come gli altri. Gli inviti che ha creato e non ancora usati non valgono più.`,
          tr`Togli la gestione`,
        ]
      : [
          tr`${u.name} gestirà il server con te?`,
          tr`Potrà invitare persone, farle rientrare, eliminarle, cambiare i loro limiti e gli accessi di Google e Microsoft. Non potrà toccare te né gli altri gestori.`,
          tr`Nomina gestore`,
        ],
    owner: [
      tr`Cedere il server a ${u.name}?`,
      tr`${u.name} diventa il proprietario e tu resti gestore. Per tornare indietro dovrà essere ${u.name} a ridarti il server.`,
      tr`Cedi il server`,
    ],
    reset: [
      tr`Nuovo accesso per ${u.name}`,
      tr`Finché non usa il collegamento non cambia nulla. ${u.name} riceverà un avviso sui dispositivi ancora collegati.`,
      tr`Crea il collegamento`,
    ],
    delete: [
      tr`Eliminare ${u.name}?`,
      tr`Spariscono da questo server le sue caselle collegate, i contatti, le regole e i messaggi non ancora spediti. La posta resta nelle sue caselle. Non si può annullare.`,
      tr`Elimina utente`,
    ],
  }[what];
  return (
    <form
      className={`password-form ${what === 'delete' || what === 'owner' ? 'attento' : ''}`}
      onSubmit={(e) => {
        e.preventDefault();
        perform(password);
      }}
    >
      <b>{title}</b>
      <div className="hint">{text}</div>
      <input
        className="input"
        type="password"
        autoComplete="current-password"
        required
        autoFocus
        placeholder={tr`La tua password di Posta`}
        aria-label={tr`La tua password di Posta`}
        value={password}
        onChange={(e) => setPassword(e.target.value)}
      />
      <div className="form-actions">
        <button type="button" className="btn ghost" onClick={close}>{tr`Annulla`}</button>
        <button type="submit" className={what === 'delete' ? 'btn pieno-rosso' : 'btn sezione'} disabled={busy}>
          {button}
        </button>
      </div>
    </form>
  );
}

export function UserCard({
  u,
  mine,
  i,
  defaults,
  opened,
  gone,
  busy,
  error: failure,
  onOpen,
  onPerform,
  onLimits,
}: {
  u: ServerUser;
  mine: ServerRole;
  i: number;
  defaults: UserLimits;
  opened: boolean;
  gone: boolean;
  busy: boolean;
  error: string;
  onOpen: () => void;
  onPerform: (what: WhatToDo, password: string) => Promise<boolean>;
  onLimits: (l: UserLimits) => Promise<boolean>;
}) {
  const [what, setWhat] = useState<WhatToDo | 'limits' | null>(null);
  const can = actions(mine, u);
  const button = (id: WhatToDo | 'limits', icon: ReactNode, text: string, red = false) =>
    can.includes(id) && (
      <button type="button" className={`azione ${red ? 'rossa' : ''}`} disabled={busy} onClick={() => setWhat(id)}>
        <span>{icon}</span>
        {text}
      </button>
    );
  return (
    <li
      className={`persona ${u.role} ${opened ? 'aperta' : ''} ${gone ? 'via' : ''}`}
      style={{ '--i': i, '--suo': avatarColor(u.name) } as CSSProperties}
    >
      <button
        type="button"
        className="persona-testa"
        aria-expanded={can.length ? opened : undefined}
        disabled={!can.length}
        onClick={() => {
          setWhat(null);
          onOpen();
        }}
      >
        <span className="persona-foto" aria-hidden="true">
          {initials({ name: u.name, address: u.name })}
          {u.role !== 'user' && <i key={u.role}>{ROLES[u.role].icon}</i>}
        </span>
        <span className="grow">
          <span className="persona-nome">
            <b>{u.name}</b>
            {u.me && <span className="persona-tu">{tr`tu`}</span>}
            {u.role !== 'user' && (
              <span className={`persona-ruolo ${u.role}`} key={u.role}>
                {ROLES[u.role].name}
              </span>
            )}
          </span>
          <span className="sub">
            {u.lastSeen ? tr`visto ${day(u.lastSeen)}` : tr`nessun dispositivo collegato`}
            {u.twoFactor && (
              <>
                {' '}
                · <ShieldCheck size={11} /> {tr`due passaggi`}
              </>
            )}
          </span>
        </span>
        {can.length > 0 && <ChevronDown className="persona-freccia" size={18} />}
      </button>
      <div className="persona-misure">
        {ITEMS.map((v) => (
          <UsageBar key={v.id} v={v} u={u} />
        ))}
      </div>
      {can.length > 0 && (
        <div className="persona-apre" inert={!opened}>
          <div>
            {!what && (
              <div className="azioni">
                {button('limits', <SlidersHorizontal size={17} />, tr`Limiti`)}
                {button(
                  'manager',
                  u.role === 'manager' ? <UserMinus size={17} /> : <ShieldCheck size={17} />,
                  u.role === 'manager' ? tr`Togli la gestione` : tr`Nomina gestore`,
                )}
                {button('owner', <Crown size={17} />, tr`Cedi il server`)}
                {button('reset', <KeyRound size={17} />, tr`Ha perso la password`)}
                {button('delete', <Trash2 size={17} />, tr`Elimina utente`, true)}
              </div>
            )}
            {what === 'limits' && (
              <Limits
                values={u.ownLimits}
                defaults={defaults}
                close={() => setWhat(null)}
                save={async (l) => (await onLimits(l)) && setWhat(null)}
              />
            )}
            {what && what !== 'limits' && (
              <Confirmation
                u={u}
                what={what}
                busy={busy}
                close={() => setWhat(null)}
                perform={(p) => void onPerform(what, p).then((ok) => ok && setWhat(null))}
              />
            )}
            {opened && failure && (
              <div className="error-text" role="alert">
                {failure}
              </div>
            )}
          </div>
        </div>
      )}
    </li>
  );
}

/** How much of its seven days an invitation still has. */
export const leftOver = (i: { createdAt: string; expiresAt: string }, now = Date.now()) => {
  const [from, a] = [Date.parse(i.createdAt), Date.parse(i.expiresAt)];
  return Math.max(0, Math.min(1, (a - now) / (a - from)));
};

/** The people on this server, for whoever manages it: who is there and how much they take, never their mail. */
export function UserSettings() {
  const qc = useQueryClient();
  const { data, error } = useQuery({ queryKey: ['users'], queryFn: api.users, staleTime: 0 });
  const [opened, setOpen] = useState<string | null>(null);
  const [gone, setGone] = useState<string | null>(null);
  const [invite, setInvite] = useState(false);
  const [note, setNote] = useState('');
  const [link, setLink] = useState<{ url: string; expiresAt: string; forWhom: string | null } | null>(null);
  /** The message, and the user it's about. */
  const [failure, setError] = useState<{ of: string | null; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const top = useRef<HTMLDivElement>(null);
  const perform = async (of: string | null, f: () => Promise<void>): Promise<boolean> => {
    setBusy(true);
    setError(null);
    try {
      await f();
      return true;
    } catch (err) {
      setError({ of, text: (err as Error).message });
      return false;
    } finally {
      setBusy(false);
    }
  };
  const setUsers = (d: ServerUsers) => qc.setQueryData(['users'], d);
  const showLink = (l: NonNullable<typeof link>) => {
    setLink(l);
    requestAnimationFrame(() => top.current?.scrollIntoView({ block: 'center', behavior: 'smooth' }));
  };
  const act = (u: ServerUser, what: WhatToDo, password: string) =>
    perform(u.id, async () => {
      if (what === 'reset') return showLink({ ...(await api.resetUser(u.id, password)), forWhom: u.name });
      if (what === 'delete') {
        const d = await api.deleteUser(u.id, password);
        // It folds away first, then the list closes over it.
        setGone(u.id);
        await new Promise((ok) => setTimeout(ok, LEAVE_MS));
        setGone(null);
        return void setUsers(d);
      }
      setUsers(
        what === 'owner'
          ? await api.giveServer(u.id, password)
          : await api.setManager(u.id, u.role !== 'manager', password),
      );
      if (what === 'owner') await qc.invalidateQueries({ queryKey: ['me'] });
    });
  const mine = data?.users.find((u) => u.me)?.role ?? 'manager';
  const counted = data?.users.length ?? 0;

  return (
    <>
      <div className="hint">{tr`Ognuno ha le sue caselle, i suoi calendari e le sue impostazioni. Qui vedi chi c'è e quanto usa, mai la loro posta.`}</div>
      {error && <div className="error-text">{(error as Error).message}</div>}
      <div ref={top} className={`invito ${link ? 'fatto' : ''}`}>
        {link ? (
          <div className="password-form" key={link.url}>
            <b>
              {link.forWhom
                ? tr`Manda questo collegamento a ${link.forWhom}`
                : tr`Manda questo collegamento a chi vuoi invitare`}
            </b>
            <ToCopy text={link.url} />
            <div className="hint">{tr`Vale una volta sola, fino al ${day(link.expiresAt)}. Chi lo apre entra: mandalo solo alla persona giusta. Non lo rivedrai più.`}</div>
            <div className="form-actions">
              {'share' in navigator && (
                <button
                  type="button"
                  className="btn"
                  onClick={() => void navigator.share({ url: link.url }).catch(() => {})}
                >{tr`Condividi`}</button>
              )}
              <button type="button" className="btn sezione" onClick={() => setLink(null)}>{tr`Fatto`}</button>
            </div>
          </div>
        ) : invite ? (
          <form
            className="password-form"
            onSubmit={(e) => {
              e.preventDefault();
              void perform(null, async () => {
                showLink({ ...(await api.inviteUser(note)), forWhom: null });
                setInvite(false);
                setNote('');
                await qc.invalidateQueries({ queryKey: ['users'] });
              });
            }}
          >
            <label className="label" htmlFor="chi-invito">{tr`Per chi è (solo per ricordartelo)`}</label>
            <input
              id="chi-invito"
              className="input"
              maxLength={60}
              autoFocus
              value={note}
              onChange={(e) => setNote(e.target.value)}
            />
            <div className="form-actions">
              <button type="button" className="btn ghost" onClick={() => setInvite(false)}>{tr`Annulla`}</button>
              <button type="submit" className="btn sezione" disabled={busy}>{tr`Crea l'invito`}</button>
            </div>
          </form>
        ) : (
          <button type="button" className="invito-tasto" onClick={() => setInvite(true)}>
            <span className="invito-icona">
              <UserPlus size={20} />
            </span>
            <span className="grow">
              <b>{tr`Invita qualcuno`}</b>
              <span className="sub">{tr`Un collegamento che vale una volta sola, per 7 giorni.`}</span>
            </span>
          </button>
        )}
        {failure && !failure.of && (
          <div className="error-text" role="alert">
            {failure.text}
          </div>
        )}
      </div>
      {!!data?.invites.length && (
        <ul className="attesa">
          {data.invites.map((x, i) => (
            <li key={x.id} style={{ '--i': i, '--resta': `${Math.round(leftOver(x) * 100)}%` } as CSSProperties}>
              <span className="attesa-tempo" aria-hidden="true">
                <Mail size={14} />
              </span>
              <span className="grow">
                <b>{x.note || tr`Invito`}</b>
                <span className="sub">{tr`in attesa, scade il ${day(x.expiresAt)}`}</span>
              </span>
              <button
                type="button"
                className="icon-btn"
                disabled={busy}
                title={tr`Togli l'invito`}
                onClick={() => void perform(null, async () => void setUsers(await api.deleteInvite(x.id)))}
              >
                <X size={16} />
              </button>
            </li>
          ))}
        </ul>
      )}
      {data && (
        <div className="persone-riquadro">
          <span className="label">{counted === 1 ? tr`1 persona` : tr`${counted} persone`}</span>
          <ul className="persone">
            {data.users.map((u, i) => (
              <UserCard
                key={u.id}
                u={u}
                mine={mine}
                i={i}
                defaults={data.limits}
                opened={opened === u.id}
                gone={gone === u.id}
                busy={busy}
                error={failure?.of === u.id ? failure.text : ''}
                onOpen={() => {
                  setError(null);
                  setOpen(opened === u.id ? null : u.id);
                }}
                onPerform={(what, password) => act(u, what, password)}
                onLimits={(l) => perform(u.id, async () => void setUsers(await api.setUserLimits(u.id, l)))}
              />
            ))}
          </ul>
        </div>
      )}
      {data && mine === 'owner' && (
        <div>
          <span className="label">
            <SlidersHorizontal size={14} /> {tr`Limiti di chi non ne ha di suoi`}
          </span>
          <div className="hint">{tr`Valgono per tutti tranne te. Abbassandoli non si toglie nulla: si fermano solo le aggiunte.`}</div>
          <Limits
            key={JSON.stringify(data.limits)}
            values={data.limits}
            defaults={null}
            save={(l) => perform('serie', async () => void setUsers(await api.setLimits(l)))}
          />
          {failure?.of === 'serie' && (
            <div className="error-text" role="alert">
              {failure.text}
            </div>
          )}
        </div>
      )}
    </>
  );
}
