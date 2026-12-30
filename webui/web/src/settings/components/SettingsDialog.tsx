import { useQueryClient } from '@tanstack/react-query';
import { ArrowUpCircle, TriangleAlert, X } from 'lucide-react';
import { useEffect, useRef, useState, type CSSProperties } from 'react';
import type { OauthProvider, Preferences, SwipeAction } from '../../../../shared/types';
import { api } from '../../core/api';
import { Dischi } from '../../writing/components/BigFiles';
import { ATTESE, nomeAttesa } from '../../writing/sendDelay';
import { NOMI } from '../../mailboxes/accountForm';
import { AccessiServer } from './ServerSignIns';
import { AssistantSettings } from './AssistantSettings';
import { SecuritySettings } from './SecuritySettings';
import { ServerVersion, useServerVersion } from './ServerVersion';
import { UserSettings } from './UserSettings';
import { SpamSettings } from '../../sorting/components/SpamSettings';
import { StarRules } from '../../sorting/components/StarRules';
import { Categorie } from '../../sorting/components/Topics';
import { type Lingua, NOMI_LINGUE, tr } from '../../core/language';
import { TEMI, type Tema } from '../../appearance/themes';
import { SceltaColore } from '../../appearance/components/AccentColor';
import { SEZIONI, type Tab, scivolaVia, versoDi } from './sections';
import { ApriScaricati, AvvioConIlPc, DimensioneInterfaccia, DimensioneTesto, Disposizione, LarghezzaRiquadri, PdfDentro, PostoDelMenu, RigheAnteprima, VersioneApp } from './DeviceSettings';
import { OfflineSettings } from '../../offline/components/OfflineSettings';
import { TransferSettings } from '../../transfer/components/TransferSettings';
import { SignatureSettings } from '../../signatures/components/SignatureSettings';
import { ReplySettings } from '../../answers/components/ReplySettings';
import { CalendarSettings } from './CalendarSettings';
import { EmailLinks, ImageDomains, PixelPermessi } from './MailSettings';
import { Notifications } from './NotificationSettings';

const SWIPE_OPTIONS: [SwipeAction, string][] = [
  ['none', tr`Niente`],
  ['archive', tr`Archivia`],
  ['delete', tr`Elimina`],
  ['toggleRead', tr`Letto / da leggere`],
  ['toggleFlag', tr`Contrassegna`],
  ['snooze', tr`Posticipa a domani`],
];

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
  const { data: uscita } = useServerVersion(gestore);
  const [v, setV] = useState(prefs);
  const [error, setError] = useState<string | null>(null);
  /** The server may have prepared the signatures after this window was opened. */
  const signed = v.signatureUse ? v : { ...v, signatureUse: prefs.signatureUse };

  const save = async (next: Preferences) => {
    setV(next);
    setError(null);
    try {
      await api.savePreferences(next);
      await qc.invalidateQueries({ queryKey: ['me'] });
      await qc.invalidateQueries({ queryKey: ['messages'] });
      if (next.blockTrackers !== v.blockTrackers || next.alwaysShowImages !== v.alwaysShowImages || next.imagesEverywhere !== v.imagesEverywhere) await qc.invalidateQueries({ queryKey: ['message'] });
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
          {gestore && uscita?.newer && tab !== 'accessi' && (
            <div className="notice nuova-versione">
              <ArrowUpCircle size={17} />
              <span className="grow">{tr`Per il server è uscita la versione ${uscita.newer}.`}</span>
              <button type="button" className="btn" onClick={() => setTab('accessi')}>{tr`Guarda`}</button>
            </div>
          )}
          {tab === 'accessi' && <ServerVersion />}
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
              <DimensioneInterfaccia />
              <DimensioneTesto />
              <LarghezzaRiquadri />
              <div>
                <label className="label" htmlFor="lingua">{tr`Lingua`}</label>
                <select id="lingua" className="select" value={v.language ?? ''} onChange={(e) => void save({ ...v, language: (e.target.value || null) as Lingua | null })}>
                  <option value="">{tr`Come il dispositivo`}</option>
                  {NOMI_LINGUE.map(([l, nome]) => <option key={l} value={l} lang={l}>{nome}</option>)}
                </select>
              </div>
              <AvvioConIlPc />
              <VersioneApp server={version} />
            </>
          )}
          {tab === 'elenco' && (
            <>
              <RigheAnteprima />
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
              <Disposizione />
              <PostoDelMenu />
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
              {v.alwaysShowImages ? (
                <div>
                  <label className="check">
                    <input type="checkbox" checked={v.imagesEverywhere} onChange={(e) => void save({ ...v, imagesEverywhere: e.target.checked })} />
                    {tr`Per tutte le mail, senza eccezioni`}
                  </label>
                  <div className="hint">{tr`Anche nello spam, nel cestino e quando il mittente sembra falso. Chi manda spam può capire che il tuo indirizzo è attivo. I pixel di tracciamento restano bloccati, se lo hai scelto qui sotto.`}</div>
                </div>
              ) : (
                <ImageDomains />
              )}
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
              <PdfDentro />
              <ApriScaricati />
              <OfflineSettings />
            </>
          )}
          {tab === 'scrittura' && (
            <>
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
              <div>
                <label className="check">
                  <input type="checkbox" checked={v.askTracking} onChange={(e) => void save({ ...v, askTracking: e.target.checked })} />
                  {tr`“Invia” chiede del pixel di lettura`}
                </label>
                <div className="hint">{tr`Se è spento il messaggio parte subito, senza pixel. Per metterlo c’è l’occhio in basso, accanto ad “Allega file”.`}</div>
              </div>
              <Dischi gestore={gestore} />
              <EmailLinks />
            </>
          )}
          {tab === 'firme' && <SignatureSettings prefs={signed} save={save} manager={gestore} />}
          {tab === 'risposte' && <ReplySettings manager={gestore} />}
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
          {tab === 'notifiche' && <Notifications prefs={v} save={save} saved={setV} />}
          {tab === 'calendario' && <CalendarSettings prefs={v} save={save} />}
          {tab === 'trasferimenti' && <TransferSettings />}
          {tab === 'assistenti' && <AssistantSettings direct={v.assistantDirect} setDirect={(assistantDirect) => void save({ ...v, assistantDirect })} />}
          {tab === 'sicurezza' && <SecuritySettings />}
          {error && <div className="error-text">{error}</div>}
        </div>
        </div>
        </div>
      </div>
    </div>
  );
}
