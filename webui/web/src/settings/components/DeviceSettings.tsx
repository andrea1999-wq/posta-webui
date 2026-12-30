import { appAndroid, cercaDaQui, piuNuova, versioneApp } from '../../core/devices';
import { CalendarDays, Layers, Mail, Star } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useAccounts } from '../../core/hooks';
import { tr } from '../../core/language';
import { COLONNE, type Colonne, scegliColonne, useColonneDiSerie } from '../../appearance/columns';
import { choosePdfInside, scegliApriPdf, useApriPdf, usePdfInside } from '../../reading/openAfter';
import { RIGHE, scegliRighe, useRighe } from '../../appearance/previewLines';
import { POSTI, type PostoMenu, scegliPosto, usePosto } from '../../appearance/menuPlace';
import { scegliLarghezza, useLarghezze, type Riquadro } from '../../appearance/paneWidths';
import { DIMENSIONI, type Dimensione, NOMI_DIMENSIONI, scegliDimensione, useDimensione } from '../../appearance/textSize';
import { SCALA, scegliScala, useScala } from '../../appearance/uiSize';

/** Only inside the PC and Android apps: they update from GitHub releases. */
export function VersioneApp({ server }: { server: string }) {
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
export function AvvioConIlPc() {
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

export function DimensioneTesto() {
  const scelta = useDimensione();
  return (
    <div>
      <label className="label">{tr`Dimensione del testo`}</label>
      <div className="segmented wide" role="group" aria-label={tr`Dimensione del testo`}>
        {(Object.keys(DIMENSIONI) as Dimensione[]).map((d) => (
          <button type="button" key={d} className={scelta === d ? 'on' : ''} aria-pressed={scelta === d} onClick={() => scegliDimensione(d)}>
            {NOMI_DIMENSIONI[d]()}
          </button>
        ))}
      </div>
      <div className="hint">{tr`Vale per tutte le schermate e i messaggi, solo su questo dispositivo.`}</div>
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

/** Three columns or two, on wide screens. */
export function Disposizione() {
  const scelte = useColonneDiSerie();
  return (
    <div className="solo-largo">
      <label className="label">{tr`Disposizione`}</label>
      <div className="segmented wide" role="group" aria-label={tr`Disposizione`}>
        {(Object.keys(COLONNE) as Colonne[]).map((c) => (
          <button type="button" key={c} className={scelte === c ? 'on' : ''} aria-pressed={scelte === c} onClick={() => scegliColonne(c)}>
            {COLONNE[c]}
          </button>
        ))}
      </div>
      <div className="hint">{tr`Con due colonne la mail aperta prende il posto dell'elenco: chiudendola torni lì. Con tre, un tasto accanto al titolo nasconde l'elenco per il momento. Solo su questo dispositivo.`}</div>
    </div>
  );
}

export function PdfDentro() {
  const dentro = usePdfInside();
  return (
    <label className="check">
      <input type="checkbox" checked={dentro} onChange={(e) => choosePdfInside(e.target.checked)} />
      <span>
        {tr`Leggi i PDF dentro Posta`}
        <div className="hint">{tr`Spento, un clic li scarica. Il lettore si carica solo quando apri un PDF. Vale solo per questo browser.`}</div>
      </span>
    </label>
  );
}

export function ApriScaricati() {
  const apre = useApriPdf();
  return (
    <label className="check">
      <input type="checkbox" checked={apre} onChange={(e) => scegliApriPdf(e.target.checked)} />
      <span>
        {tr`Apri i PDF appena scaricati`}
        <div className="hint">{tr`In una scheda nuova. Vale solo per questo browser.`}</div>
      </span>
    </label>
  );
}

/** How much of each message the list lets one read. */
export function RigheAnteprima() {
  const scelte = useRighe();
  return (
    <div>
      <label className="label">{tr`Righe di anteprima nell'elenco`}</label>
      <div className="segmented wide" role="group" aria-label={tr`Righe di anteprima nell'elenco`}>
        {RIGHE.map((n) => (
          <button type="button" key={n} className={scelte === n ? 'on' : ''} aria-pressed={scelte === n} onClick={() => scegliRighe(n)}>
            {n || tr`Nessuna`}
          </button>
        ))}
      </div>
      {/* The same classes as the real list: what the choice does shows at once. */}
      <div className="prova-righe" aria-hidden="true">
        <div className="row-top">
          <span className="row-from">Anna Rossi</span>
          <span className="row-date">09:41</span>
        </div>
        <div className="row-subject"><span>{tr`Cena di sabato`}</span></div>
        <div className="row-snippet">{tr`Ciao, ti scrivo per la cena di sabato: pensavo di trovarci alle otto da me, così abbiamo tempo di cucinare insieme. Porta pure chi vuoi, basta che me lo dici entro venerdì. Se preferisci un altro giorno va bene lo stesso, per esempio domenica a pranzo. Fammi sapere anche se c’è qualcosa che non mangi.`}</div>
      </div>
      <div className="hint">{tr`Quanto testo di ogni mail si vede sotto l'oggetto, solo su questo dispositivo.`}</div>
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

/** Panes are resized by dragging: here one finds out, and puts them back. The window behind is covered, so what happened is said. */
export function LarghezzaRiquadri() {
  const scelte = Object.keys(useLarghezze()) as Riquadro[];
  const [fatto, setFatto] = useState(false);
  const rimetti = () => {
    scelte.forEach((r) => scegliLarghezza(r, null));
    setFatto(true);
  };
  return (
    <div className="solo-largo">
      <label className="label">{tr`Larghezza dei riquadri`}</label>
      <button type="button" className="btn" disabled={!scelte.length} onClick={rimetti}>{tr`Rimetti le larghezze di serie`}</button>
      <div className="hint" role="status">
        {scelte.length ? tr`Trascina il bordo fra menu, elenco e messaggio. Vale solo su questo dispositivo.` : fatto ? tr`Fatto: menu ed elenco sono tornati alla larghezza di serie.` : tr`Menu ed elenco sono già alla larghezza di serie. Per cambiarla trascina il loro bordo.`}
      </div>
    </div>
  );
}
