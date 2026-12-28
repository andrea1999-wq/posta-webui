import { useQuery, useQueryClient } from '@tanstack/react-query';
import { ChevronDown, Crown, HardDrive, Inbox, KeyRound, Mail, Send, ShieldCheck, SlidersHorizontal, Trash2, UserMinus, UserPlus, X } from 'lucide-react';
import { useRef, useState, type CSSProperties, type ReactNode } from 'react';
import type { ServerRole, ServerUser, ServerUsers, UserLimits } from '../../../../shared/types';
import { api } from '../../core/api';
import { ORA, tr } from '../../core/language';
import { avatarColor, initials, LINGUA } from '../../core/util';
import { DaCopiare } from './AssistantSettings';

const giorno = (iso: string) => new Date(iso).toLocaleString(LINGUA, { day: 'numeric', month: 'short', ...ORA });
const VIA_MS = 260;

type Voce = keyof UserLimits;
const VOCI: { id: Voce; nome: string; che: string; icona: ReactNode; max: number }[] = [
  { id: 'accounts', nome: tr`Caselle collegate`, che: tr`Ogni casella tiene aperti dei collegamenti sul server.`, icona: <Inbox size={15} />, max: 50 },
  { id: 'sends', nome: tr`Messaggi al giorno`, che: tr`Quanti ne può spedire in un giorno, con tutte le sue caselle.`, icona: <Send size={15} />, max: 100000 },
  { id: 'cache', nome: tr`Spazio (MB)`, che: tr`Le mail tenute pronte sul server, per aprirle subito. Oltre, le più vecchie si riprendono dalla casella.`, icona: <HardDrive size={15} />, max: 100000 },
];
export const usato = (u: Pick<ServerUser, 'accounts' | 'sends' | 'cache'>, v: Voce) => (v === 'cache' ? Math.round(u.cache / 104857.6) / 10 : u[v]);
/** From 0 to 100; null: there's no limit. */
export const quota = (n: number, limite: number | null | undefined) => (limite ? Math.min(100, Math.round((n / limite) * 100)) : null);

/** What each one may do to another: the same rules as the server (`sotto` in users.rs). */
export function azioni(io: ServerRole, u: Pick<ServerUser, 'role' | 'me'>): ('limits' | 'manager' | 'owner' | 'reset' | 'delete')[] {
  if (u.me || u.role === 'owner' || (io !== 'owner' && u.role !== 'user')) return [];
  return io === 'owner' ? ['limits', 'manager', 'owner', 'reset', 'delete'] : ['limits', 'reset', 'delete'];
}

const RUOLI: Record<ServerRole, { nome: string; icona: ReactNode }> = {
  owner: { nome: tr`Proprietario`, icona: <Crown size={12} /> },
  manager: { nome: tr`Gestore`, icona: <ShieldCheck size={12} /> },
  user: { nome: '', icona: null },
};

function Misura({ v, u }: { v: (typeof VOCI)[number]; u: ServerUser }) {
  const n = usato(u, v.id);
  const limite = u.limits[v.id];
  const q = quota(n, limite);
  return (
    <span className={`misura ${q !== null && q >= 100 ? 'piena' : q !== null && q >= 80 ? 'quasi' : ''}`} title={v.nome}>
      <span className="misura-testo">
        {v.icona}
        <b>{n.toLocaleString(LINGUA)}</b>
        <span>/ {limite ? limite.toLocaleString(LINGUA) : '∞'}</span>
        <span className="sr-only">{v.nome}</span>
      </span>
      <span className="misura-barra"><i style={{ width: `${q ?? 0}%` }} /></span>
    </span>
  );
}

/** Like everyone else, a number, or as much as they like. `serie` null: these are the limits of everyone else. */
export function Limiti({ valori, serie, salva, chiudi }: { valori: UserLimits; serie: UserLimits | null; salva: (l: UserLimits) => Promise<unknown>; chiudi?: () => void }) {
  const [l, setL] = useState(valori);
  const metti = (v: Voce, n: number | null) => setL({ ...l, [v]: n });
  const cambiati = VOCI.some((v) => l[v.id] !== valori[v.id]);
  return (
    <form
      className="limiti"
      onSubmit={(e) => {
        e.preventDefault();
        void salva(l);
      }}
    >
      {VOCI.map((v) => {
        const n = l[v.id];
        const come = n === null ? 'serie' : n === 0 ? 'libero' : 'numero';
        const numero = () => metti(v.id, (n || serie?.[v.id] || valori[v.id]) || { accounts: 5, sends: 200, cache: 50 }[v.id]);
        return (
          <div className="limite" key={v.id}>
            <span className="label">{v.icona} {v.nome}</span>
            <span className="limite-scelta">
              <span className="segmented" role="group" aria-label={v.nome}>
                {serie && <button type="button" className={come === 'serie' ? 'on' : ''} aria-pressed={come === 'serie'} onClick={() => metti(v.id, null)}>{tr`Come tutti`} ({serie[v.id] || '∞'})</button>}
                <button type="button" className={come === 'numero' ? 'on' : ''} aria-pressed={come === 'numero'} onClick={numero}>{tr`Al massimo`}</button>
                <button type="button" className={come === 'libero' ? 'on' : ''} aria-pressed={come === 'libero'} onClick={() => metti(v.id, 0)}>{tr`Senza limite`}</button>
              </span>
              {come === 'numero' && <input className="input" type="number" inputMode="numeric" min={1} max={v.max} required aria-label={v.nome} value={n || ''} onChange={(e) => metti(v.id, Math.max(1, Math.min(v.max, Math.round(Number(e.target.value)) || 1)))} />}
            </span>
            <span className="hint">{v.che}</span>
          </div>
        );
      })}
      <div className="form-actions">
        {chiudi && <button type="button" className="btn ghost" onClick={chiudi}>{tr`Annulla`}</button>}
        <button type="submit" className="btn sezione" disabled={!cambiati}>{tr`Salva i limiti`}</button>
      </div>
    </form>
  );
}

type Cosa = 'manager' | 'owner' | 'reset' | 'delete';
/** The question before doing something to a user, with what will happen and one's own password. */
function Conferma({ u, cosa, fai, chiudi, busy }: { u: ServerUser; cosa: Cosa; fai: (password: string) => void; chiudi: () => void; busy: boolean }) {
  const [password, setPassword] = useState('');
  const toglie = u.role === 'manager';
  const [titolo, testo, tasto] = {
    manager: toglie
      ? [tr`Togliere la gestione a ${u.name}?`, tr`Resta un utente come gli altri. Gli inviti che ha creato e non ancora usati non valgono più.`, tr`Togli la gestione`]
      : [tr`${u.name} gestirà il server con te?`, tr`Potrà invitare persone, farle rientrare, eliminarle, cambiare i loro limiti e gli accessi di Google e Microsoft. Non potrà toccare te né gli altri gestori.`, tr`Nomina gestore`],
    owner: [tr`Cedere il server a ${u.name}?`, tr`${u.name} diventa il proprietario e tu resti gestore. Per tornare indietro dovrà essere ${u.name} a ridarti il server.`, tr`Cedi il server`],
    reset: [tr`Nuovo accesso per ${u.name}`, tr`Finché non usa il collegamento non cambia nulla. ${u.name} riceverà un avviso sui dispositivi ancora collegati.`, tr`Crea il collegamento`],
    delete: [tr`Eliminare ${u.name}?`, tr`Spariscono da questo server le sue caselle collegate, i contatti, le regole e i messaggi non ancora spediti. La posta resta nelle sue caselle. Non si può annullare.`, tr`Elimina utente`],
  }[cosa];
  return (
    <form
      className={`password-form ${cosa === 'delete' || cosa === 'owner' ? 'attento' : ''}`}
      onSubmit={(e) => {
        e.preventDefault();
        fai(password);
      }}
    >
      <b>{titolo}</b>
      <div className="hint">{testo}</div>
      <input className="input" type="password" autoComplete="current-password" required autoFocus placeholder={tr`La tua password di Posta`} aria-label={tr`La tua password di Posta`} value={password} onChange={(e) => setPassword(e.target.value)} />
      <div className="form-actions">
        <button type="button" className="btn ghost" onClick={chiudi}>{tr`Annulla`}</button>
        <button type="submit" className={cosa === 'delete' ? 'btn pieno-rosso' : 'btn sezione'} disabled={busy}>{tasto}</button>
      </div>
    </form>
  );
}

export function Persona({ u, io, i, serie, aperta, via, busy, errore, onApri, onFai, onLimiti }: {
  u: ServerUser; io: ServerRole; i: number; serie: UserLimits; aperta: boolean; via: boolean; busy: boolean; errore: string;
  onApri: () => void; onFai: (cosa: Cosa, password: string) => Promise<boolean>; onLimiti: (l: UserLimits) => Promise<boolean>;
}) {
  const [cosa, setCosa] = useState<Cosa | 'limits' | null>(null);
  const puo = azioni(io, u);
  const tasto = (id: Cosa | 'limits', icona: ReactNode, testo: string, rosso = false) =>
    puo.includes(id) && (
      <button type="button" className={`azione ${rosso ? 'rossa' : ''}`} disabled={busy} onClick={() => setCosa(id)}>
        <span>{icona}</span>
        {testo}
      </button>
    );
  return (
    <li className={`persona ${u.role} ${aperta ? 'aperta' : ''} ${via ? 'via' : ''}`} style={{ '--i': i, '--suo': avatarColor(u.name) } as CSSProperties}>
      <button type="button" className="persona-testa" aria-expanded={puo.length ? aperta : undefined} disabled={!puo.length} onClick={() => { setCosa(null); onApri(); }}>
        <span className="persona-foto" aria-hidden="true">
          {initials({ name: u.name, address: u.name })}
          {u.role !== 'user' && <i key={u.role}>{RUOLI[u.role].icona}</i>}
        </span>
        <span className="grow">
          <span className="persona-nome">
            <b>{u.name}</b>
            {u.me && <span className="persona-tu">{tr`tu`}</span>}
            {u.role !== 'user' && <span className={`persona-ruolo ${u.role}`} key={u.role}>{RUOLI[u.role].nome}</span>}
          </span>
          <span className="sub">
            {u.lastSeen ? tr`visto ${giorno(u.lastSeen)}` : tr`nessun dispositivo collegato`}
            {u.twoFactor && <> · <ShieldCheck size={11} /> {tr`due passaggi`}</>}
          </span>
        </span>
        {puo.length > 0 && <ChevronDown className="persona-freccia" size={18} />}
      </button>
      <div className="persona-misure">{VOCI.map((v) => <Misura key={v.id} v={v} u={u} />)}</div>
      {puo.length > 0 && (
        <div className="persona-apre" inert={!aperta}>
          <div>
            {!cosa && (
              <div className="azioni">
                {tasto('limits', <SlidersHorizontal size={17} />, tr`Limiti`)}
                {tasto('manager', u.role === 'manager' ? <UserMinus size={17} /> : <ShieldCheck size={17} />, u.role === 'manager' ? tr`Togli la gestione` : tr`Nomina gestore`)}
                {tasto('owner', <Crown size={17} />, tr`Cedi il server`)}
                {tasto('reset', <KeyRound size={17} />, tr`Ha perso la password`)}
                {tasto('delete', <Trash2 size={17} />, tr`Elimina utente`, true)}
              </div>
            )}
            {cosa === 'limits' && <Limiti valori={u.ownLimits} serie={serie} chiudi={() => setCosa(null)} salva={async (l) => (await onLimiti(l)) && setCosa(null)} />}
            {cosa && cosa !== 'limits' && <Conferma u={u} cosa={cosa} busy={busy} chiudi={() => setCosa(null)} fai={(p) => void onFai(cosa, p).then((ok) => ok && setCosa(null))} />}
            {aperta && errore && <div className="error-text" role="alert">{errore}</div>}
          </div>
        </div>
      )}
    </li>
  );
}

/** How much of its seven days an invitation still has. */
export const resta = (i: { createdAt: string; expiresAt: string }, ora = Date.now()) => {
  const [da, a] = [Date.parse(i.createdAt), Date.parse(i.expiresAt)];
  return Math.max(0, Math.min(1, (a - ora) / (a - da)));
};

/** The people on this server, for whoever manages it: who is there and how much they take, never their mail. */
export function UserSettings() {
  const qc = useQueryClient();
  const { data, error } = useQuery({ queryKey: ['users'], queryFn: api.users, staleTime: 0 });
  const [aperta, setAperta] = useState<string | null>(null);
  const [via, setVia] = useState<string | null>(null);
  const [invita, setInvita] = useState(false);
  const [nota, setNota] = useState('');
  const [link, setLink] = useState<{ url: string; expiresAt: string; per: string | null } | null>(null);
  /** The message, and the user it's about. */
  const [errore, setErrore] = useState<{ di: string | null; testo: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const cima = useRef<HTMLDivElement>(null);
  const fai = async (di: string | null, f: () => Promise<void>): Promise<boolean> => {
    setBusy(true);
    setErrore(null);
    try {
      await f();
      return true;
    } catch (err) {
      setErrore({ di, testo: (err as Error).message });
      return false;
    } finally {
      setBusy(false);
    }
  };
  const nuovi = (d: ServerUsers) => qc.setQueryData(['users'], d);
  const mostraLink = (l: NonNullable<typeof link>) => {
    setLink(l);
    requestAnimationFrame(() => cima.current?.scrollIntoView({ block: 'center', behavior: 'smooth' }));
  };
  const agisci = (u: ServerUser, cosa: Cosa, password: string) =>
    fai(u.id, async () => {
      if (cosa === 'reset') return mostraLink({ ...(await api.resetUser(u.id, password)), per: u.name });
      if (cosa === 'delete') {
        const d = await api.deleteUser(u.id, password);
        // It folds away first, then the list closes over it.
        setVia(u.id);
        await new Promise((ok) => setTimeout(ok, VIA_MS));
        setVia(null);
        return void nuovi(d);
      }
      nuovi(cosa === 'owner' ? await api.giveServer(u.id, password) : await api.setManager(u.id, u.role !== 'manager', password));
      if (cosa === 'owner') await qc.invalidateQueries({ queryKey: ['me'] });
    });
  const io = data?.users.find((u) => u.me)?.role ?? 'manager';
  const contati = data?.users.length ?? 0;

  return (
    <>
      <div className="hint">{tr`Ognuno ha le sue caselle, i suoi calendari e le sue impostazioni. Qui vedi chi c'è e quanto usa, mai la loro posta.`}</div>
      {error && <div className="error-text">{(error as Error).message}</div>}
      <div ref={cima} className={`invito ${link ? 'fatto' : ''}`}>
        {link ? (
          <div className="password-form" key={link.url}>
            <b>{link.per ? tr`Manda questo collegamento a ${link.per}` : tr`Manda questo collegamento a chi vuoi invitare`}</b>
            <DaCopiare testo={link.url} />
            <div className="hint">{tr`Vale una volta sola, fino al ${giorno(link.expiresAt)}. Chi lo apre entra: mandalo solo alla persona giusta. Non lo rivedrai più.`}</div>
            <div className="form-actions">
              {'share' in navigator && <button type="button" className="btn" onClick={() => void navigator.share({ url: link.url }).catch(() => {})}>{tr`Condividi`}</button>}
              <button type="button" className="btn sezione" onClick={() => setLink(null)}>{tr`Fatto`}</button>
            </div>
          </div>
        ) : invita ? (
          <form
            className="password-form"
            onSubmit={(e) => {
              e.preventDefault();
              void fai(null, async () => {
                mostraLink({ ...(await api.inviteUser(nota)), per: null });
                setInvita(false);
                setNota('');
                await qc.invalidateQueries({ queryKey: ['users'] });
              });
            }}
          >
            <label className="label" htmlFor="chi-invito">{tr`Per chi è (solo per ricordartelo)`}</label>
            <input id="chi-invito" className="input" maxLength={60} autoFocus value={nota} onChange={(e) => setNota(e.target.value)} />
            <div className="form-actions">
              <button type="button" className="btn ghost" onClick={() => setInvita(false)}>{tr`Annulla`}</button>
              <button type="submit" className="btn sezione" disabled={busy}>{tr`Crea l'invito`}</button>
            </div>
          </form>
        ) : (
          <button type="button" className="invito-tasto" onClick={() => setInvita(true)}>
            <span className="invito-icona"><UserPlus size={20} /></span>
            <span className="grow">
              <b>{tr`Invita qualcuno`}</b>
              <span className="sub">{tr`Un collegamento che vale una volta sola, per 7 giorni.`}</span>
            </span>
          </button>
        )}
        {errore && !errore.di && <div className="error-text" role="alert">{errore.testo}</div>}
      </div>
      {!!data?.invites.length && (
        <ul className="attesa">
          {data.invites.map((x, i) => (
            <li key={x.id} style={{ '--i': i, '--resta': `${Math.round(resta(x) * 100)}%` } as CSSProperties}>
              <span className="attesa-tempo" aria-hidden="true"><Mail size={14} /></span>
              <span className="grow">
                <b>{x.note || tr`Invito`}</b>
                <span className="sub">{tr`in attesa, scade il ${giorno(x.expiresAt)}`}</span>
              </span>
              <button type="button" className="icon-btn" disabled={busy} title={tr`Togli l'invito`} onClick={() => void fai(null, async () => void nuovi(await api.deleteInvite(x.id)))}><X size={16} /></button>
            </li>
          ))}
        </ul>
      )}
      {data && (
        <div className="persone-riquadro">
          <span className="label">{contati === 1 ? tr`1 persona` : tr`${contati} persone`}</span>
          <ul className="persone">
            {data.users.map((u, i) => (
              <Persona
                key={u.id}
                u={u}
                io={io}
                i={i}
                serie={data.limits}
                aperta={aperta === u.id}
                via={via === u.id}
                busy={busy}
                errore={errore?.di === u.id ? errore.testo : ''}
                onApri={() => {
                  setErrore(null);
                  setAperta(aperta === u.id ? null : u.id);
                }}
                onFai={(cosa, password) => agisci(u, cosa, password)}
                onLimiti={(l) => fai(u.id, async () => void nuovi(await api.setUserLimits(u.id, l)))}
              />
            ))}
          </ul>
        </div>
      )}
      {data && io === 'owner' && (
        <div>
          <span className="label"><SlidersHorizontal size={14} /> {tr`Limiti di chi non ne ha di suoi`}</span>
          <div className="hint">{tr`Valgono per tutti tranne te. Abbassandoli non si toglie nulla: si fermano solo le aggiunte.`}</div>
          <Limiti key={JSON.stringify(data.limits)} valori={data.limits} serie={null} salva={(l) => fai('serie', async () => void nuovi(await api.setLimits(l)))} />
          {errore?.di === 'serie' && <div className="error-text" role="alert">{errore.testo}</div>}
        </div>
      )}
    </>
  );
}
