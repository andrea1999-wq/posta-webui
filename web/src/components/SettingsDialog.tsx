import { appAndroid, appSalva, cercaDaQui, piuNuova, versioneApp } from '../devices';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Bell, Bot, CalendarDays, Funnel, KeyRound, Layers, List, Mail, MailOpen, Palette, PenLine, ShieldCheck, Star, TriangleAlert, Users, X } from 'lucide-react';
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import type { DomainName, NotificationContent, OauthProvider, Preferences, SwipeAction } from '../../../shared/types';
import { api } from '../api';
import { ATTESE, nomeAttesa } from '../sendDelay';
import { useAccounts, useCalendars } from '../hooks';
import { destinazione, scrivibili } from './Invite';
import { IOS } from '../ios';
import { handlerTemplate } from '../mailto';
import { NOMI } from '../accountForm';
import { AccessiServer } from './ServerSignIns';
import { Dischi } from './BigFiles';
import { AssistantSettings } from './AssistantSettings';
import { SecuritySettings } from './SecuritySettings';
import { UserSettings } from './UserSettings';
import { SpamSettings } from './SpamSettings';
import { StarRules } from './StarRules';
import { Categorie } from './Topics';
import { TransferSettings } from './TransferSettings';
import { currentEnvironment, currentSubscription, disablePush, enablePush, pushAvailability, type PushAvailability } from '../push';
import { type Lingua, NOMI_LINGUE, tr, trn } from '../language';
import { TEMI, type Tema } from '../themes';
import { SceltaColore } from './AccentColor';
import { POSTI, type PostoMenu, scegliPosto, usePosto } from '../menuPlace';
import { scegliLarghezza, useLarghezze, type Riquadro } from '../paneWidths';
import { collect } from '../offlineCollect';
import { canKeep, DAYS, setOfflineDays, turnOffline, updatedAt, useAway, useOffline, useOfflineDays } from '../offline';
import { formatListDate, formatSize } from '../util';
import { DIMENSIONI, type Dimensione, nomiDimensioni, scegliDimensione, useDimensione } from '../textSize';
import { SCALA, scegliScala, useScala } from '../uiSize';

const SWIPE_OPTIONS: [SwipeAction, string][] = [
  ['none', tr`Niente`],
  ['archive', tr`Archivia`],
  ['delete', tr`Elimina`],
  ['toggleRead', tr`Letto / da leggere`],
  ['toggleFlag', tr`Contrassegna`],
  ['snooze', tr`Posticipa a domani`],
];

export type Tab = 'aspetto' | 'elenco' | 'lettura' | 'scrittura' | 'filtri' | 'notifiche' | 'sicurezza' | 'assistenti' | 'utenti' | 'accessi';
/** Each section has its own colour, the same in the Android and PC apps. `stacco`: a gap in the menu before it. */
export const SEZIONI: { id: Tab; nome: string; che: string; colore: string; icona: ReactNode; stacco?: boolean }[] = [
  { id: 'aspetto', nome: tr`Aspetto`, che: tr`Tema, colore, dimensioni e lingua`, colore: '#8b5cf6', icona: <Palette size={17} /> },
  { id: 'elenco', nome: tr`Elenco`, che: tr`Come si vedono i messaggi e il menu`, colore: '#2563eb', icona: <List size={17} /> },
  { id: 'lettura', nome: tr`Lettura`, che: tr`Immagini, pixel, allegati e copia della posta`, colore: '#0e7f9c', icona: <MailOpen size={17} />, stacco: true },
  { id: 'scrittura', nome: tr`Scrittura`, che: tr`Firma, invio e file grandi`, colore: '#c2570c', icona: <PenLine size={17} /> },
  { id: 'filtri', nome: tr`Filtri`, che: tr`Gruppi, categorie, contrassegni e spam`, colore: '#15803d', icona: <Funnel size={17} /> },
  { id: 'notifiche', nome: tr`Notifiche`, che: tr`Quando avvisarti e che cosa mostrare`, colore: '#dc2626', icona: <Bell size={17} />, stacco: true },
  { id: 'sicurezza', nome: tr`Sicurezza`, che: tr`Password, verifica in due passaggi e passkey`, colore: '#4f46e5', icona: <ShieldCheck size={17} /> },
  { id: 'assistenti', nome: tr`Assistenti`, che: tr`Chi può usare la tua posta al posto tuo`, colore: '#be185d', icona: <Bot size={17} />, stacco: true },
  { id: 'utenti', nome: tr`Utenti`, che: tr`Chi usa questo server, chi lo gestisce e quanto può usare`, colore: '#a21caf', icona: <Users size={17} /> },
  { id: 'accessi', nome: tr`Accessi`, che: tr`Entrare dal sito di Google e Microsoft`, colore: '#a16207', icona: <KeyRound size={17} /> },
];
/** Which way the pages move going from one section to another: like turning towards the one chosen. */
export const versoDi = (da: Tab, a: Tab): 'avanti' | 'indietro' => (SEZIONI.findIndex((x) => x.id === a) > SEZIONI.findIndex((x) => x.id === da) ? 'avanti' : 'indietro');

/** A picture of the page being left, which slides away while the new one comes in. */
function scivolaVia(pagina: HTMLElement | null, verso: string) {
  if (!pagina?.parentElement || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  const copia = pagina.cloneNode(true) as HTMLElement;
  copia.querySelectorAll('[id]').forEach((x) => x.removeAttribute('id'));
  const scelte = pagina.querySelectorAll('select');
  copia.querySelectorAll('select').forEach((x, i) => (x.selectedIndex = scelte[i]!.selectedIndex));
  copia.className = `dialog-body esce ${verso}`;
  copia.inert = true;
  copia.setAttribute('aria-hidden', 'true');
  pagina.parentElement.append(copia);
  copia.scrollTop = pagina.scrollTop;
  copia.addEventListener('animationend', (e) => e.target === copia && copia.remove());
  window.setTimeout(() => copia.remove(), 1000);
}

/** Only inside the PC and Android apps: they update from GitHub releases. */
function VersioneApp({ server }: { server: string }) {
  const ua = navigator.userAgent;
  const app = versioneApp(ua);
  if (!app) return null;
  return (
    <div>
      <label className="label">{tr`Aggiornamenti dell'app`}</label>
      <div className="notify-row">
        <span className="hint grow">
          {piuNuova(server, app) ? tr`Hai la ${app}, è pronta la ${server}.` : tr`Hai la ${app}, la più recente.`} {tr`Si aggiorna da sola.`}{' '}
          {!cercaDaQui(app) && !appAndroid(ua) && tr`Per farlo subito: tasto destro sull'icona di Posta vicino all'orologio, “Cerca aggiornamenti”.`}
        </span>
        {(cercaDaQui(app) || appAndroid(ua)) && (
          <a className="btn" href="posta-app:aggiorna">
            {tr`Cerca aggiornamenti`}
          </a>
        )}
      </div>
    </div>
  );
}

/** Only in the PC app, which tells the current state with `window.postaAvvio`; versions that don't tell show nothing. */
function AvvioConIlPc() {
  const leggi = () => (window as { postaAvvio?: boolean }).postaAvvio;
  const [acceso, setAcceso] = useState(leggi);
  useEffect(() => {
    const f = () => setAcceso(leggi());
    f();
    window.addEventListener('posta-avvio', f);
    return () => window.removeEventListener('posta-avvio', f);
  }, []);
  if (acceso === undefined || !versioneApp(navigator.userAgent)) return null;
  return (
    <div>
      <label className="check">
        <input type="checkbox" checked={acceso} onChange={(e) => window.location.assign(e.target.checked ? 'posta-app:avvio-si' : 'posta-app:avvio-no')} />
        {/Windows/.test(navigator.userAgent) ? tr`Avvia all'avvio di Windows` : tr`Avvia insieme al PC`}
      </label>
      <div className="hint">{tr`Posta parte da sola quando accedi al PC e resta vicino all'orologio.`}</div>
    </div>
  );
}

/** Only in the PC app, which tells the folder with `window.postaCartella`: empty is the ordinary downloads folder. */
function CartellaScaricati() {
  const leggi = () => (window as { postaCartella?: string }).postaCartella;
  const [cartella, setCartella] = useState(leggi);
  useEffect(() => {
    const f = () => setCartella(leggi());
    f();
    window.addEventListener('posta-cartella', f);
    return () => window.removeEventListener('posta-cartella', f);
  }, []);
  if (cartella === undefined || !appSalva(navigator.userAgent)) return null;
  return (
    <div>
      <label className="label">{tr`Dove salvare i file scaricati`}</label>
      <div className="notify-row">
        <span className="hint grow percorso">{cartella || tr`Nella cartella Download`}</span>
        {cartella && (
          <a className="btn" href="posta-app:cartella-download">
            {tr`Usa Download`}
          </a>
        )}
        <a className="btn" href="posta-app:cartella-scegli">
          {tr`Cambia`}
        </a>
      </div>
      <div className="hint">{tr`Vale per gli allegati e per tutto ciò che scarichi, solo su questo dispositivo.`}</div>
    </div>
  );
}

export function DimensioneTesto() {
  const scelta = useDimensione();
  return (
    <div>
      <label className="label">{tr`Dimensione del testo`}</label>
      <div className="segmented wide" role="group" aria-label={tr`Dimensione del testo`}>
        {(Object.keys(DIMENSIONI) as Dimensione[]).map((d) => (
          <button type="button" key={d} className={scelta === d ? 'on' : ''} aria-pressed={scelta === d} onClick={() => scegliDimensione(d)}>
            {nomiDimensioni()[d]}
          </button>
        ))}
      </div>
      <div className="hint">{tr`Vale per tutte le schermate e i messaggi, solo su questo dispositivo.`}</div>
    </div>
  );
}

/** The mail of the last days kept on this device (offline.ts). */
function WithoutServer() {
  const qc = useQueryClient();
  const on = useOffline();
  const days = useOfflineDays();
  const away = useAway();
  const [working, setWorking] = useState(false);
  const [size, setSize] = useState<number | null>(null);
  useEffect(() => {
    if (on) void navigator.storage?.estimate?.().then((e) => setSize(e.usage ?? null), () => {});
  }, [on, working]);
  const gather = async () => {
    setWorking(true);
    await collect('now');
    setWorking(false);
  };
  const change = async (yes: boolean) => {
    await turnOffline(yes);
    qc.setDefaultOptions({ queries: { ...qc.getDefaultOptions().queries, networkMode: yes ? 'always' : 'online' } });
    if (!yes) return;
    // Asks the browser not to empty it on its own when space runs out.
    void navigator.storage?.persist?.().catch(() => {});
    await gather();
  };
  const at = updatedAt();
  return (
    <div>
      <label className="check">
        <input type="checkbox" checked={on} onChange={(e) => void change(e.target.checked)} />
        {tr`Leggi la posta anche senza server`}
      </label>
      <div className="hint">
        {tr`Tiene su questo dispositivo i messaggi degli ultimi giorni, protetti dal suo blocco. Si cancellano quando esci.`}
        {IOS && ` ${tr`Se lo spazio finisce o non apri Posta per settimane, l’iPhone può cancellarli: si riscaricano da soli.`}`}
      </div>
      {on && (
        <>
          <div className="segmented wide" role="group" aria-label={tr`Leggi la posta anche senza server`} style={{ marginTop: 10 }}>
            {DAYS.map((n) => (
              <button type="button" key={n} className={days === n ? 'on' : ''} aria-pressed={days === n} onClick={() => { setOfflineDays(n); void gather(); }}>
                {tr`${n} giorni`}
              </button>
            ))}
          </div>
          <div className="hint" role="status">
            {working && !away ? tr`Scarico i messaggi…` : [size !== null && tr`Occupa ${formatSize(size)}.`, at > 0 && tr`Aggiornata: ${formatListDate(new Date(at).toISOString())}.`].filter(Boolean).join(' ')}
          </div>
        </>
      )}
    </div>
  );
}

/** Everything bigger or smaller together. It changes only when the slider is let go, or it would run away from the finger. */
export function DimensioneInterfaccia() {
  const ora = useScala();
  const [prova, setProva] = useState<number | null>(null);
  const lascia = () => {
    if (prova !== null) scegliScala(prova);
    setProva(null);
  };
  return (
    <div>
      <label className="label" htmlFor="scala">
        {tr`Dimensione dell’interfaccia`}: {prova ?? ora}%
      </label>
      <input id="scala" type="range" style={{ width: '100%', accentColor: 'var(--accent-fill)' }} min={SCALA.min} max={SCALA.max} step={SCALA.passo} value={prova ?? ora} onChange={(e) => setProva(Number(e.target.value))} onPointerUp={lascia} onKeyUp={lascia} onBlur={lascia} />
      {ora !== 100 && (
        <button type="button" className="btn" onClick={() => scegliScala(100)}>
          {tr`Torna alla dimensione normale`}
        </button>
      )}
      <div className="hint">{tr`Rimpicciolisce o ingrandisce tutto insieme: icone, spazi e testo. Solo su questo dispositivo.`}</div>
    </div>
  );
}

/** Where the menu keeps the lists of every mailbox, with a small picture of each choice. */
export function PostoDelMenu() {
  const scelto = usePosto();
  const caselle = useAccounts(true).data ?? [];
  const generali = [[<Layers size={10} />, tr`Tutte le caselle`], [<Star size={10} />, tr`Contrassegnate`], [<CalendarDays size={10} />, tr`Calendario`]] as const;
  return (
    <div>
      <label className="label">{tr`Menu`}</label>
      <div className="posto-menu" role="group" aria-label={tr`Menu`}>
        {(Object.keys(POSTI) as PostoMenu[]).map((p) => {
          const comuni = <span className="comuni">{generali.map(([icona, nome]) => <span key={nome}>{icona} {nome}</span>)}</span>;
          return (
            <button type="button" key={p} className={scelto === p ? 'on' : ''} aria-pressed={scelto === p} onClick={() => scegliPosto(p)}>
              <span className="mini" aria-hidden="true">
                {p === 'sopra' && comuni}
                <span>{(caselle.length ? caselle.slice(0, 2).map((c) => c.name) : [tr`Casella`]).map((nome, i) => <span key={i}><Mail size={10} /> {nome}</span>)}</span>
                {p === 'sotto' && comuni}
              </span>
              {POSTI[p]}
            </button>
          );
        })}
      </div>
      <div className="hint">{tr`Dove stanno Tutte le caselle, Contrassegnate e le altre voci comuni, solo su questo dispositivo.`}</div>
    </div>
  );
}

/** Panes are resized by dragging: here one finds out, and puts them back. */
function LarghezzaRiquadri() {
  const scelte = Object.keys(useLarghezze()) as Riquadro[];
  return (
    <div className="solo-largo">
      <label className="label">{tr`Larghezza dei riquadri`}</label>
      <div className="hint">{tr`Trascina il bordo fra menu, elenco e messaggio. Vale solo su questo dispositivo.`}</div>
      {scelte.length > 0 && <button type="button" className="btn" onClick={() => scelte.forEach((r) => scegliLarghezza(r, null))}>{tr`Rimetti le larghezze di serie`}</button>}
    </div>
  );
}

/** What to do with the appointments (.ics) received by mail. */
function InvitiRicevuti({ prefs, save }: { prefs: Preferences; save: (p: Preferences) => Promise<void> }) {
  const calendari = scrivibili(useCalendars(true).data);
  return (
    <div>
      <label className="label" htmlFor="inviti">{tr`Appuntamenti ricevuti per posta`}</label>
      <select id="inviti" className="select" value={destinazione(prefs, calendari) ?? ''} onChange={(e) => void save({ ...prefs, inviteTarget: e.target.value })}>
        <option value="">{tr`Chiedi ogni volta dove metterli`}</option>
        {calendari.map((c) => (
          <option key={c.id} value={c.id}>
            {tr`Nel calendario ${c.name}`}
          </option>
        ))}
        <option value="app">{tr`Aprili con un'altra app`}</option>
      </select>
      <div className="hint">
        {tr`Vale per gli allegati .ics, come inviti e prenotazioni: li aggiungi con un tocco dal messaggio, e se cambiano si aggiornano lì. La risposta parte solo se la scegli tu.`}
        {!calendari.length && ` ${tr`Per salvarli in Posta collega prima un calendario in cui si può scrivere.`}`}
      </div>
    </div>
  );
}

/** The signature for all mailboxes and, for those with more than one, the different ones. */
function Firme({ prefs, save }: { prefs: Preferences; save: (p: Preferences) => Promise<void> }) {
  const caselle = useAccounts(true).data ?? [];
  const [casella, setCasella] = useState('');
  const sua = casella ? prefs.signatures[casella] : undefined;
  const salvata = casella ? (sua ?? '') : prefs.signature;
  const [testo, setTesto] = useState(salvata);
  const metti = (s: string | undefined) => {
    if (!casella) return save({ ...prefs, signature: s ?? '' });
    const { [casella]: _, ...altre } = prefs.signatures;
    return save({ ...prefs, signatures: s === undefined ? altre : { ...altre, [casella]: s } });
  };
  const scegli = (id: string) => {
    setCasella(id);
    setTesto(id ? (prefs.signatures[id] ?? '') : prefs.signature);
  };
  return (
    <div>
      <label className="label" htmlFor="firma">
        {tr`Firma`}
      </label>
      {caselle.length > 1 && (
        <select className="select" style={{ marginBottom: 8 }} aria-label={tr`Casella della firma`} value={casella} onChange={(e) => scegli(e.target.value)}>
          <option value="">{tr`Tutte le caselle`}</option>
          {caselle.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
              {prefs.signatures[c.id] !== undefined && ` ${tr`(diversa)`}`}
            </option>
          ))}
        </select>
      )}
      {casella && (
        <label className="check" style={{ marginBottom: 8 }}>
          <input
            type="checkbox"
            checked={sua !== undefined}
            onChange={(e) => {
              setTesto(e.target.checked ? prefs.signature : '');
              void metti(e.target.checked ? prefs.signature : undefined);
            }}
          />{' '}
          {tr`Firma diversa per questa casella`}
        </label>
      )}
      {(!casella || sua !== undefined) && (
        <textarea id="firma" className="input area" rows={3} maxLength={2000} placeholder={tr`Nessuna firma`} value={testo} onChange={(e) => setTesto(e.target.value)} onBlur={() => testo !== salvata && void metti(testo)} />
      )}
    </div>
  );
}

export function SettingsDialog({ prefs, hasPassword, version, gestore, mancano, initialTab = 'aspetto', onClose }: { prefs: Preferences; hasPassword: boolean; version: string; /** Manages the server: can turn on Google's and Microsoft's sign-ins. */ gestore: boolean; mancano: OauthProvider[]; initialTab?: Tab; onClose: () => void }) {
  const qc = useQueryClient();
  const [{ tab, verso }, setPagina] = useState<{ tab: Tab; verso: string }>({ tab: initialTab, verso: '' });
  const pagina = useRef<HTMLDivElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const setTab = (t: Tab) => {
    if (t === tab) return;
    const verso = versoDi(tab, t);
    scivolaVia(pagina.current, verso);
    setPagina({ tab: t, verso });
  };
  // On a phone the menu is a strip: the chosen section stays in sight.
  useEffect(() => {
    const m = menu.current;
    const b = m?.querySelector<HTMLElement>('[aria-selected="true"]');
    if (m && b) m.scrollTo({ left: b.offsetLeft - (m.clientWidth - b.offsetWidth) / 2, behavior: verso ? 'smooth' : 'auto' });
  }, [tab, verso]);
  const sezione = SEZIONI.find((x) => x.id === tab)!;
  const [v, setV] = useState(prefs);
  const [error, setError] = useState<string | null>(null);

  const save = async (next: Preferences) => {
    setV(next);
    setError(null);
    try {
      await api.savePreferences(next);
      await qc.invalidateQueries({ queryKey: ['me'] });
      await qc.invalidateQueries({ queryKey: ['messages'] });
      if (next.blockTrackers !== v.blockTrackers || next.alwaysShowImages !== v.alwaysShowImages) await qc.invalidateQueries({ queryKey: ['message'] });
    } catch (err) {
      setError((err as Error).message);
    }
  };

  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog settings" role="dialog" aria-modal="true">
        <div className="dialog-head">
          <h2>{tr`Impostazioni`}</h2>
          <button className="icon-btn" onClick={onClose} title={tr`Chiudi`}>
            <X size={17} />
          </button>
        </div>
        <div className="settings-corpo">
        <div className="settings-menu" role="tablist" ref={menu}>
          {SEZIONI.filter(({ id }) => (id === 'accessi' || id === 'utenti' ? gestore : (id !== 'sicurezza' && id !== 'assistenti') || hasPassword)).map(({ id, nome, colore, icona, stacco }) => (
            <button key={id} role="tab" aria-selected={tab === id} className={`${tab === id ? 'on' : ''} ${stacco ? 'stacco' : ''}`} style={{ '--sezione': colore } as CSSProperties} onClick={() => setTab(id)}>
              <span className="sezione-icona">{icona}</span>
              <span>{nome}</span>
              {id === 'accessi' && mancano.length > 0 && <i className="da-fare" aria-label={tr`Da configurare`} />}
            </button>
          ))}
        </div>
        <div className="settings-pagine" style={{ '--sezione': sezione.colore } as CSSProperties}>
        <div className={`dialog-body ${verso && `entra ${verso}`}`} key={tab} ref={pagina}>
          <header className="sezione-testa">
            <span className="sezione-icona">{sezione.icona}</span>
            <div>
              <h3>{sezione.nome}</h3>
              <span>{sezione.che}</span>
            </div>
          </header>
          {gestore && mancano.length > 0 && tab !== 'accessi' && (
            <div className="notice warn">
              <TriangleAlert size={17} />
              <span className="grow">{mancano.length > 1 ? tr`L'accesso dal sito di Google e Microsoft non è ancora configurato.` : tr`L'accesso dal sito di ${NOMI[mancano[0]!]} non è ancora configurato.`}</span>
              <button type="button" className="btn" onClick={() => setTab('accessi')}>{tr`Configura`}</button>
            </div>
          )}
          {tab === 'accessi' && <AccessiServer />}
          {tab === 'utenti' && <UserSettings />}
          {tab === 'aspetto' && (
            <>
              <div>
                <label className="label">{tr`Tema`}</label>
                <div className="temi" role="group" aria-label={tr`Tema`}>
                  {(['system', ...(Object.keys(TEMI) as Tema[])] as const).map((t) => {
                    const [fondo, riquadro, accento] = t === 'system' ? ['linear-gradient(115deg, #f2f3f7 50%, #000 50%)', '#8a8f9c', '#0a64f0'] : TEMI[t].campione;
                    return (
                      <button type="button" key={t} className={v.theme === t ? 'on' : ''} aria-pressed={v.theme === t} onClick={() => void save({ ...v, theme: t })}>
                        <span className="tema-campione" style={{ background: fondo }} aria-hidden="true">
                          <i style={{ background: riquadro }} />
                          <b style={{ background: accento }} />
                        </span>
                        {t === 'system' ? tr`Automatico` : TEMI[t].nome()}
                      </button>
                    );
                  })}
                </div>
              </div>
              <div>
                <label className="label">{tr`Colore`}</label>
                <SceltaColore value={v.accent} onChange={(accent) => void save({ ...v, accent })} />
              </div>
              <DimensioneTesto />
              <DimensioneInterfaccia />
              <div>
                <label className="label" htmlFor="lingua">{tr`Lingua`}</label>
                <select id="lingua" className="select" value={v.language ?? ''} onChange={(e) => void save({ ...v, language: (e.target.value || null) as Lingua | null })}>
                  <option value="">{tr`Come il dispositivo`}</option>
                  {NOMI_LINGUE.map(([l, nome]) => <option key={l} value={l} lang={l}>{nome}</option>)}
                </select>
              </div>
              <AvvioConIlPc />
              <VersioneApp server={version} />
              <div className="hint">
                {tr`Versione del server: ${version}`}
                <br />
                {trn`Posta è software libero, con licenza ${<a href="https://github.com/andrea1999-wq/posta-api" target="_blank" rel="noopener noreferrer">
                  AGPL-3.0
                </a>}.`}
              </div>
            </>
          )}
          {tab === 'elenco' && (
            <>
              <div>
                <label className="check">
                  <input type="checkbox" checked={v.contactPhotos} onChange={(e) => void save({ ...v, contactPhotos: e.target.checked })} />
                  {tr`Foto dei mittenti`}
                </label>
                <div className="hint">
                  {tr`Il server le cerca su Gravatar, Libravatar, DuckDuckGo o sul sito del mittente: quei servizi vedono di chi si chiede la foto, mai il tuo indirizzo IP. Spenta, si vedono le iniziali.`}
                </div>
              </div>
              <div>
                <label className="label">{tr`Messaggi per pagina`}</label>
                <select className="select" value={v.pageSize} onChange={(e) => void save({ ...v, pageSize: Number(e.target.value) })}>
                  {[25, 50, 100].map((n) => (
                    <option key={n} value={n}>
                      {n}
                    </option>
                  ))}
                </select>
              </div>
              <div className="grid2">
                {(['swipeRight', 'swipeLeft'] as const).map((key) => (
                  <div key={key}>
                    <label className="label">{key === 'swipeRight' ? tr`Scorri a destra` : tr`Scorri a sinistra`}</label>
                    <select className="select" value={v[key]} onChange={(e) => void save({ ...v, [key]: e.target.value as SwipeAction })}>
                      {SWIPE_OPTIONS.map(([value, label]) => (
                        <option key={value} value={value}>
                          {label}
                        </option>
                      ))}
                    </select>
                  </div>
                ))}
              </div>
              <PostoDelMenu />
              <LarghezzaRiquadri />
            </>
          )}
          {tab === 'lettura' && (
            <>
              <label className="check">
                <input type="checkbox" checked={v.markReadOnOpen} onChange={(e) => void save({ ...v, markReadOnOpen: e.target.checked })} />
                {tr`Segna come letti i messaggi aperti`}
              </label>
              <div>
                <label className="check">
                  <input type="checkbox" checked={v.alwaysShowImages} onChange={(e) => void save({ ...v, alwaysShowImages: e.target.checked })} />
                  {tr`Mostra sempre le immagini`}
                </label>
                <div className="hint">
                  {tr`Le immagini esterne si vedono appena apri un messaggio, senza chiedere. Restano bloccate nello spam, nel cestino e quando il mittente sembra falso. Le scarica il server, ma chi scrive può capire che hai aperto il messaggio.`}
                </div>
              </div>
              {!v.alwaysShowImages && <ImageDomains />}
              <div>
                <label className="check">
                  <input type="checkbox" checked={v.blockTrackers} onChange={(e) => void save({ ...v, blockTrackers: e.target.checked })} />
                  {tr`Blocca i pixel di tracciamento degli altri`}
                </label>
                <div className="hint">
                  {tr`Le immagini invisibili di Amazon, Google, Mailchimp e simili non si scaricano mai, nemmeno quando mostri le immagini o le permetti a un dominio. Il messaggio aperto ti avvisa se ce n'è uno.`}
                </div>
              </div>
              {v.blockTrackers && <PixelPermessi />}
              <CartellaScaricati />
              <InvitiRicevuti prefs={v} save={save} />
              {canKeep() && !appAndroid(navigator.userAgent) && <WithoutServer />}
              <TransferSettings />
            </>
          )}
          {tab === 'scrittura' && (
            <>
              <Firme prefs={v} save={save} />
              <div>
                <label className="label" htmlFor="attesa">{tr`Dopo “Invia” aspetta`}</label>
                <select id="attesa" className="select" value={v.undoSendSeconds} onChange={(e) => void save({ ...v, undoSendSeconds: Number(e.target.value) })}>
                  {[...new Set([...ATTESE, v.undoSendSeconds])].sort((a, b) => a - b).map((n) => (
                    <option key={n} value={n}>
                      {nomeAttesa(n)}
                    </option>
                  ))}
                </select>
                <div className="hint">{tr`Finché non parte puoi fermare il messaggio con “Annulla” o da “In uscita”. Parte anche se chiudi Posta.`}</div>
              </div>
              <Dischi gestore={gestore} />
              <EmailLinks />
            </>
          )}
          {tab === 'filtri' && (
            <>
              <div>
                <label className="check">
                  <input type="checkbox" checked={v.smartInbox} onChange={(e) => void save({ ...v, smartInbox: e.target.checked })} />
                  {tr`Posta smart`}
                </label>
                <div className="hint">{tr`Divide la posta nuova in Persone, Notifiche e Newsletter. Il gruppo di un mittente si corregge dal messaggio aperto.`}</div>
              </div>
              <Categorie />
              <StarRules />
              <SpamSettings prefs={v} save={save} />
            </>
          )}
          {tab === 'notifiche' && <Notifications prefs={v} save={save} />}
          {tab === 'assistenti' && <AssistantSettings />}
          {tab === 'sicurezza' && <SecuritySettings />}
          {error && <div className="error-text">{error}</div>}
        </div>
        </div>
        </div>
      </div>
    </div>
  );
}

/** Sender domains whose mail loads remote images automatically (subdomains included). */
/** Senders allowed to know when their messages are opened. Added from the message. */
function PixelPermessi() {
  const qc = useQueryClient();
  const q = useQuery({ queryKey: ['pixelAllowed'], queryFn: api.pixelAllowed });
  const [error, setError] = useState<string | null>(null);
  if (!q.data?.length) return null;
  const togli = async (chi: string) => {
    setError(null);
    try {
      qc.setQueryData(['pixelAllowed'], await api.blockPixel(chi));
      await qc.invalidateQueries({ queryKey: ['message'] });
    } catch (err) {
      setError((err as Error).message);
    }
  };
  return (
    <div>
      <label className="label">{tr`Possono sapere quando apri i loro messaggi`}</label>
      <ul className="domain-list">
        {q.data.map((chi) => (
          <li key={chi}>
            <span>{chi}</span>
            <button className="icon-btn" title={tr`Togli ${chi}`} onClick={() => void togli(chi)}>
              <X size={15} />
            </button>
          </li>
        ))}
      </ul>
      {error && <div className="error-text">{error}</div>}
    </div>
  );
}

function ImageDomains() {
  const qc = useQueryClient();
  const domains = useQuery({ queryKey: ['imageDomains'], queryFn: api.imageDomains });
  const [input, setInput] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const change = async (run: () => Promise<DomainName[]>) => {
    setBusy(true);
    setError(null);
    try {
      qc.setQueryData(['imageDomains'], await run());
      await qc.invalidateQueries({ queryKey: ['message'] });
      return true;
    } catch (err) {
      setError((err as Error).message);
      return false;
    } finally {
      setBusy(false);
    }
  };

  const add = async () => {
    if (input.trim() && (await change(() => api.addImageDomain(input.trim())))) setInput('');
  };

  return (
    <div>
      <label className="label">{tr`Mostra sempre le immagini di`}</label>
      {domains.data && domains.data.length > 0 ? (
        <ul className="domain-list">
          {domains.data.map((d) => (
            <li key={d.domain}>
              <span title={d.display !== d.domain ? d.domain : undefined}>{d.display}</span>
              <button className="icon-btn" disabled={busy} title={tr`Togli ${d.display}`} onClick={() => void change(() => api.removeImageDomain(d.domain))}>
                <X size={15} />
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <div className="hint">{domains.isLoading ? tr`Carico…` : tr`Nessuno: le immagini restano bloccate finché non le chiedi tu.`}</div>
      )}
      <form
        className="domain-add"
        onSubmit={(e) => {
          e.preventDefault();
          void add();
        }}
      >
        <input className="input" value={input} onChange={(e) => setInput(e.target.value)} placeholder="example.com" aria-label={tr`Dominio da ammettere`} maxLength={300} />
        <button className="btn" type="submit" disabled={busy || !input.trim()}>
          {tr`Aggiungi`}
        </button>
      </form>
      <div className="hint">{tr`Vale anche per i sottodomini, mai per i messaggi che falliscono il controllo del mittente (DMARC).`}</div>
      {(error || domains.error) && <div className="error-text">{error ?? (domains.error as Error).message}</div>}
    </div>
  );
}

/** Ask the browser to open mailto: links (on any website) in Posta. */
function EmailLinks() {
  const [asked, setAsked] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const supported = window.isSecureContext && typeof navigator.registerProtocolHandler === 'function';

  const register = () => {
    setError(null);
    try {
      navigator.registerProtocolHandler('mailto', handlerTemplate(window.location.origin));
      setAsked(true);
    } catch (err) {
      setError((err as Error).message);
    }
  };

  return (
    <div>
      <label className="label">{tr`Link agli indirizzi email`}</label>
      {supported ? (
        <>
          <button className="btn" onClick={register}>
            {tr`Aprili con Posta`}
          </button>
          <div className="hint">
            {asked
              ? tr`Conferma la richiesta del browser (a volte è un’icona nella barra degli indirizzi). Si annulla dalle impostazioni del browser.`
              : tr`Un clic su un indirizzo email in qualsiasi sito apre un nuovo messaggio qui.`}
          </div>
        </>
      ) : (
        <div className="hint">
          {window.isSecureContext
            ? tr`Questo browser non sa aprire con Posta gli indirizzi degli altri siti.`
            : tr`Serve una connessione HTTPS.`}
        </div>
      )}
      {error && <div className="error-text">{error}</div>}
    </div>
  );
}

/** Web Push on this device, plus how much the notifications may reveal (a per-user preference). */
function Notifications({ prefs, save }: { prefs: Preferences; save: (p: Preferences) => Promise<void> }) {
  const [availability, setAvailability] = useState<PushAvailability>(() => pushAvailability(currentEnvironment()));
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [info, setInfo] = useState<string | null>(null);

  useEffect(() => {
    if (availability !== 'available') return setEnabled(false);
    void currentSubscription()
      .then((sub) => setEnabled(!!sub && Notification.permission === 'granted'))
      .catch(() => setEnabled(false));
  }, [availability]);

  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    setInfo(null);
    try {
      await fn();
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(false);
      setAvailability(pushAvailability(currentEnvironment()));
    }
  };

  const toggle = (on: boolean) =>
    run(async () => {
      if (on) await enablePush();
      else await disablePush();
      setEnabled(on);
    });

  const test = () =>
    run(async () => {
      const { delivered } = await api.testPush();
      setInfo(delivered > 1 ? tr`Inviata a ${delivered} dispositivi.` : delivered ? tr`Inviata a un dispositivo.` : tr`Nessun dispositivo ha accettato la notifica.`);
    });

  return (
    <div>
      <label className="label">{tr`Su questo dispositivo`}</label>
      {availability === 'app' && (
        <div className="notify-row">
          <span className="hint grow">{tr`Gli avvisi li mostra l'app, collegata direttamente al tuo server.`} {appAndroid(navigator.userAgent) ? trn`Si accendono e spengono dalle ${<a href="posta-app:impostazioni">{tr`impostazioni dell'app`}</a>}.` : tr`Si accendono e spengono dalla sua icona vicino all'orologio.`}</span>
          <button className="btn" disabled={busy} onClick={() => void test()}>
            {tr`Prova`}
          </button>
        </div>
      )}
      {availability === 'needs-install' && (
        <div className="hint">
          {tr`Su iPhone e iPad le notifiche funzionano solo con Posta nella schermata Home: tocca Condividi, “Aggiungi alla schermata Home”, poi aprila da lì.`}
        </div>
      )}
      {availability === 'denied' && (
        <div className="hint">{tr`Le notifiche sono bloccate per questo sito: permettile nelle impostazioni del browser e riapri questa finestra.`}</div>
      )}
      {availability === 'unsupported' && (
        <div className="hint">
          {window.isSecureContext ? tr`Questo browser non supporta le notifiche.` : tr`Per le notifiche serve una connessione HTTPS.`}
        </div>
      )}
      {availability === 'available' && (
        <div className="notify-row">
          <label className="check">
            <input type="checkbox" checked={!!enabled} disabled={busy || enabled === null} onChange={(e) => void toggle(e.target.checked)} />
            {tr`Avvisami della posta nuova`}
          </label>
          {enabled && (
            <button className="btn" disabled={busy} onClick={() => void test()}>
              {tr`Prova`}
            </button>
          )}
        </div>
      )}
      <label className="check" style={{ marginTop: 12 }}>
        <input type="checkbox" checked={prefs.notifyPeopleOnly} onChange={(e) => void save({ ...prefs, notifyPeopleOnly: e.target.checked })} />
        {tr`Solo per i messaggi di persone`}
      </label>
      <label className="check" style={{ marginTop: 12 }}>
        <input type="checkbox" checked={prefs.eventReminders} onChange={(e) => void save({ ...prefs, eventReminders: e.target.checked })} />
        {tr`Promemoria degli appuntamenti`}
      </label>
      <div style={{ marginTop: 12 }}>
        <label className="label" htmlFor="notify-content">
          {tr`Cosa mostrano`}
        </label>
        <select
          id="notify-content"
          className="select"
          value={prefs.notificationContent}
          onChange={(e) => void save({ ...prefs, notificationContent: e.target.value as NotificationContent })}
        >
          <option value="preview">{tr`Mittente, oggetto e inizio del messaggio`}</option>
          <option value="full">{tr`Mittente e oggetto`}</option>
          <option value="minimal">{tr`Solo “Nuovo messaggio” e la casella`}</option>
        </select>
      </div>
      <div className="hint">
        {tr`Arrivano quando Posta non è aperta davanti a te.`}{' '}{availability !== 'app' && <>{tr`Passano dal servizio di Google, Mozilla o Apple, cifrate: le legge solo il tuo dispositivo.`}</>}
      </div>
      {info && <div className="hint">{info}</div>}
      {error && <div className="error-text">{error}</div>}
    </div>
  );
}
