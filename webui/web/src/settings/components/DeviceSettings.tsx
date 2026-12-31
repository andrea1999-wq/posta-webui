import { appAndroid, canSearchUpdates, newest, appVersion } from '../../core/devices';
import { CalendarDays, Layers, Mail, Star } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useAccounts } from '../../core/hooks';
import { tr } from '../../core/language';
import { COLUMNS, type Columns, chooseColumns, useDefaultColumns } from '../../appearance/columns';
import { choosePdfInside, chooseOpenPdf, useOpenPdf, usePdfInside } from '../../reading/openAfter';
import { ROWS, chooseLines, useRows } from '../../appearance/previewLines';
import { PLACES, type MenuPlace, choosePlace, usePlace } from '../../appearance/menuPlace';
import { chooseWidth, useWidths, type Pane } from '../../appearance/paneWidths';
import { SIZES, type SizeChoice, SIZE_NAMES, chooseSize, useSizeChoice } from '../../appearance/textSize';
import { SCALE, chooseScale, useScale } from '../../appearance/uiSize';

/** Only inside the PC and Android apps: they update from GitHub releases. */
export function AppVersion({ server }: { server: string }) {
  const ua = navigator.userAgent;
  const app = appVersion(ua);
  if (!app) return null;
  return (
    <div>
      <label className="label">{tr`Aggiornamenti dell'app`}</label>
      <div className="notify-row">
        <span className="hint grow">
          {newest(server, app) ? tr`Hai la ${app}, è pronta la ${server}.` : tr`Hai la ${app}, la più recente.`}{' '}
          {tr`Si aggiorna da sola.`}{' '}
          {!canSearchUpdates(app) &&
            !appAndroid(ua) &&
            tr`Per farlo subito: tasto destro sull'icona di Posta vicino all'orologio, “Cerca aggiornamenti”.`}
        </span>
        {(canSearchUpdates(app) || appAndroid(ua)) && (
          <a className="btn" href="posta-app:aggiorna">
            {tr`Cerca aggiornamenti`}
          </a>
        )}
      </div>
    </div>
  );
}

/** Only in the PC app, which tells the current state with `window.postaAvvio`; versions that don't tell show nothing. */
export function StartWithPc() {
  const read = () => (window as { postaAvvio?: boolean }).postaAvvio;
  const [enabled, setEnabled] = useState(read);
  useEffect(() => {
    const f = () => setEnabled(read());
    f();
    window.addEventListener('posta-avvio', f);
    return () => window.removeEventListener('posta-avvio', f);
  }, []);
  if (enabled === undefined || !appVersion(navigator.userAgent)) return null;
  return (
    <div>
      <label className="check">
        <input
          type="checkbox"
          checked={enabled}
          onChange={(e) => window.location.assign(e.target.checked ? 'posta-app:avvio-si' : 'posta-app:avvio-no')}
        />
        {/Windows/.test(navigator.userAgent) ? tr`Avvia all'avvio di Windows` : tr`Avvia insieme al PC`}
      </label>
      <div className="hint">{tr`Posta parte da sola quando accedi al PC e resta vicino all'orologio.`}</div>
    </div>
  );
}

export function TextSize() {
  const choice = useSizeChoice();
  return (
    <div>
      <label className="label">{tr`Dimensione del testo`}</label>
      <div className="segmented wide" role="group" aria-label={tr`Dimensione del testo`}>
        {(Object.keys(SIZES) as SizeChoice[]).map((d) => (
          <button
            type="button"
            key={d}
            className={choice === d ? 'on' : ''}
            aria-pressed={choice === d}
            onClick={() => chooseSize(d)}
          >
            {SIZE_NAMES[d]()}
          </button>
        ))}
      </div>
      <div className="hint">{tr`Vale per tutte le schermate e i messaggi, solo su questo dispositivo.`}</div>
    </div>
  );
}

/** Everything bigger or smaller together. It changes only when the slider is let go, or it would run away from the finger. */
export function InterfaceSize() {
  const current = useScale();
  const [preview, setPreview] = useState<number | null>(null);
  const leave = () => {
    if (preview !== null) chooseScale(preview);
    setPreview(null);
  };
  return (
    <div>
      <label className="label" htmlFor="scala">
        {tr`Dimensione dell’interfaccia`}: {preview ?? current}%
      </label>
      <input
        id="scala"
        type="range"
        style={{ width: '100%', accentColor: 'var(--accent-fill)' }}
        min={SCALE.min}
        max={SCALE.max}
        step={SCALE.step}
        value={preview ?? current}
        onChange={(e) => setPreview(Number(e.target.value))}
        onPointerUp={leave}
        onKeyUp={leave}
        onBlur={leave}
      />
      {current !== 100 && (
        <button type="button" className="btn" onClick={() => chooseScale(100)}>
          {tr`Torna alla dimensione normale`}
        </button>
      )}
      <div className="hint">{tr`Rimpicciolisce o ingrandisce tutto insieme: icone, spazi e testo. Solo su questo dispositivo.`}</div>
    </div>
  );
}

/** Three columns or two, on wide screens. */
export function Disposition() {
  const choices = useDefaultColumns();
  return (
    <div className="solo-largo">
      <label className="label">{tr`Disposizione`}</label>
      <div className="segmented wide" role="group" aria-label={tr`Disposizione`}>
        {(Object.keys(COLUMNS) as Columns[]).map((c) => (
          <button
            type="button"
            key={c}
            className={choices === c ? 'on' : ''}
            aria-pressed={choices === c}
            onClick={() => chooseColumns(c)}
          >
            {COLUMNS[c]}
          </button>
        ))}
      </div>
      <div className="hint">{tr`Con due colonne la mail aperta prende il posto dell'elenco: chiudendola torni lì. Con tre, un tasto accanto al titolo nasconde l'elenco per il momento. Solo su questo dispositivo.`}</div>
    </div>
  );
}

export function InlinePdf() {
  const inside = usePdfInside();
  return (
    <label className="check">
      <input type="checkbox" checked={inside} onChange={(e) => choosePdfInside(e.target.checked)} />
      <span>
        {tr`Leggi i PDF dentro Posta`}
        <div className="hint">{tr`Spento, un clic li scarica. Il lettore si carica solo quando apri un PDF. Vale solo per questo browser.`}</div>
      </span>
    </label>
  );
}

export function OpenDownloads() {
  const opens = useOpenPdf();
  return (
    <label className="check">
      <input type="checkbox" checked={opens} onChange={(e) => chooseOpenPdf(e.target.checked)} />
      <span>
        {tr`Apri i PDF appena scaricati`}
        <div className="hint">{tr`In una scheda nuova. Vale solo per questo browser.`}</div>
      </span>
    </label>
  );
}

/** How much of each message the list lets one read. */
export function PreviewLines() {
  const choices = useRows();
  return (
    <div>
      <label className="label">{tr`Righe di anteprima nell'elenco`}</label>
      <div className="segmented wide" role="group" aria-label={tr`Righe di anteprima nell'elenco`}>
        {ROWS.map((n) => (
          <button
            type="button"
            key={n}
            className={choices === n ? 'on' : ''}
            aria-pressed={choices === n}
            onClick={() => chooseLines(n)}
          >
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
        <div className="row-subject">
          <span>{tr`Cena di sabato`}</span>
        </div>
        <div className="row-snippet">{tr`Ciao, ti scrivo per la cena di sabato: pensavo di trovarci alle otto da me, così abbiamo tempo di cucinare insieme. Porta pure chi vuoi, basta che me lo dici entro venerdì. Se preferisci un altro giorno va bene lo stesso, per esempio domenica a pranzo. Fammi sapere anche se c’è qualcosa che non mangi.`}</div>
      </div>
      <div className="hint">{tr`Quanto testo di ogni mail si vede sotto l'oggetto, solo su questo dispositivo.`}</div>
    </div>
  );
}

/** Where the menu keeps the lists of every mailbox, with a small picture of each choice. */
export function MenuPlaceSetting() {
  const chosen = usePlace();
  const mailboxes = useAccounts(true).data ?? [];
  const general = [
    [<Layers size={10} />, tr`Tutte le caselle`],
    [<Star size={10} />, tr`Contrassegnate`],
    [<CalendarDays size={10} />, tr`Calendario`],
  ] as const;
  return (
    <div>
      <label className="label">{tr`Menu`}</label>
      <div className="posto-menu" role="group" aria-label={tr`Menu`}>
        {(Object.keys(PLACES) as MenuPlace[]).map((p) => {
          const common = (
            <span className="comuni">
              {general.map(([icon, name]) => (
                <span key={name}>
                  {icon} {name}
                </span>
              ))}
            </span>
          );
          return (
            <button
              type="button"
              key={p}
              className={chosen === p ? 'on' : ''}
              aria-pressed={chosen === p}
              onClick={() => choosePlace(p)}
            >
              <span className="mini" aria-hidden="true">
                {p === 'sopra' && common}
                <span>
                  {(mailboxes.length ? mailboxes.slice(0, 2).map((c) => c.name) : [tr`Casella`]).map((name, i) => (
                    <span key={i}>
                      <Mail size={10} /> {name}
                    </span>
                  ))}
                </span>
                {p === 'sotto' && common}
              </span>
              {PLACES[p]}
            </button>
          );
        })}
      </div>
      <div className="hint">{tr`Dove stanno Tutte le caselle, Contrassegnate e le altre voci comuni, solo su questo dispositivo.`}</div>
    </div>
  );
}

/** Panes are resized by dragging: here one finds out, and puts them back. The window behind is covered, so what happened is said. */
export function PaneWidth() {
  const choices = Object.keys(useWidths()) as Pane[];
  const [done, setDone] = useState(false);
  const putBack = () => {
    choices.forEach((r) => chooseWidth(r, null));
    setDone(true);
  };
  return (
    <div className="solo-largo">
      <label className="label">{tr`Larghezza dei riquadri`}</label>
      <button
        type="button"
        className="btn"
        disabled={!choices.length}
        onClick={putBack}
      >{tr`Rimetti le larghezze di serie`}</button>
      <div className="hint" role="status">
        {choices.length
          ? tr`Trascina il bordo fra menu, elenco e messaggio. Vale solo su questo dispositivo.`
          : done
            ? tr`Fatto: menu ed elenco sono tornati alla larghezza di serie.`
            : tr`Menu ed elenco sono già alla larghezza di serie. Per cambiarla trascina il loro bordo.`}
      </div>
    </div>
  );
}
