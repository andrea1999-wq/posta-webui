import {
  Baseline,
  Bold,
  Highlighter,
  Image,
  Italic,
  Link,
  List,
  ListIndentDecrease,
  ListIndentIncrease,
  ListOrdered,
  Minus,
  Plus,
  Quote,
  RemoveFormatting,
  SeparatorHorizontal,
  Strikethrough,
  Table,
  TextAlignCenter,
  TextAlignEnd,
  TextAlignJustify,
  TextAlignStart,
  Underline,
} from 'lucide-react';
import { useEffect, useRef, useState, type CSSProperties, type RefObject } from 'react';
import { tr } from '../../core/language';
import {
  FONTS,
  Formatting,
  LARGEST,
  MARKERS,
  readSize,
  SIZES,
  SMALLEST,
  TINTS,
  WIDTHS,
  type Align,
  type Block,
  type Look,
  type TableChange,
} from '../formatting';
import { lighten, readPhoto } from '../photo';
import { PictureFrame } from '../pictureFrame';
import { caretAt, place, placeOf, removePicture } from '../pictures';
import { Tool } from './ComposerParts';
import { PicturePanel } from './PicturePanel';

type Panel = 'color' | 'marker' | 'table';
const ROWS = 6;
const COLUMNS = 8;
export const PICTURES = 'image/png,image/jpeg,image/gif,image/webp';

interface Props {
  editor: RefObject<HTMLDivElement | null>;
  onLink: () => void;
  onError: (t: string) => void;
  /** For a signature: pictures no wider than `most` pixels (0: as they are), shown `start` wide at first. */
  photos?: { most: number; start: number; widths: number[] };
}

/** The bar above the text. What needs more than a button opens in a strip below it, so on a phone nothing covers the text. */
export function Toolbar({ editor, onLink, onError, photos }: Props) {
  const format = useRef<Formatting>(null);
  const picker = useRef<HTMLInputElement>(null);
  const insertRef = useRef<(files: File[]) => Promise<void>>(async () => {});
  const [look, setLook] = useState<Look | null>(null);
  const [panel, setPanel] = useState<Panel | null>(null);

  useEffect(() => {
    const root = editor.current;
    if (!root) return;
    const f = new Formatting(root);
    format.current = f;
    const moved = () => {
      const current = f.look();
      // Elsewhere, for example in the size: the bar keeps showing the text.
      if (!current) return;
      f.remember();
      setLook(current);
    };
    const frame = new PictureFrame(root, f, tr`Trascina per spostare l’immagine`);
    const written = () => {
      f.settle();
      if (f.image()) setLook(f.look());
    };
    const dropped = (e: DragEvent) => {
      const pictures = [...(e.dataTransfer?.files ?? [])].filter((x) => PICTURES.split(',').includes(x.type));
      if (!pictures.length) return;
      e.preventDefault();
      const at = caretAt(root.ownerDocument, e.clientX, e.clientY);
      if (at && root.contains(at.startContainer)) {
        root.focus({ preventScroll: true });
        const s = root.ownerDocument.getSelection()!;
        s.removeAllRanges();
        s.addRange(at);
        f.remember();
      }
      void insertRef.current(pictures);
    };
    const pressed = (e: MouseEvent) => e.target instanceof HTMLImageElement && f.choose(e.target);
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Tab' && !e.ctrlKey && !e.altKey && f.tab(e.shiftKey)) e.preventDefault();
    };
    document.addEventListener('selectionchange', moved);
    root.addEventListener('input', written);
    root.addEventListener('click', pressed);
    root.addEventListener('keydown', key);
    root.addEventListener('drop', dropped);
    return () => {
      document.removeEventListener('selectionchange', moved);
      root.removeEventListener('input', written);
      root.removeEventListener('click', pressed);
      root.removeEventListener('keydown', key);
      root.removeEventListener('drop', dropped);
      frame.off();
    };
  }, [editor]);

  const run = (what: (f: Formatting) => void) => {
    const f = format.current;
    if (!f) return;
    f.restore();
    what(f);
    setLook((l) => f.look() ?? l);
  };
  const toggle = (p: Panel) => setPanel((x) => (x === p ? null : p));
  const insert = async (files: File[]) => {
    for (const x of files) {
      try {
        const src = await lighten(await readPhoto(x), photos?.most ?? 0);
        format.current?.restore();
        const image = await format.current?.insertImage(src);
        if (!image) continue;
        if (photos && image.naturalWidth > photos.start) format.current?.resize(photos.start, image);
        format.current?.choose(image);
      } catch {
        onError(tr`Immagine non leggibile: ${x.name}`);
      }
    }
  };

  insertRef.current = insert;
  /** Something about the picture chosen, which stays chosen. */
  const onPicture = (what: (root: HTMLElement, image: HTMLImageElement) => void) => {
    const root = editor.current;
    const image = format.current?.image() ?? (format.current?.restore(), format.current?.image());
    if (!root || !image) return;
    what(root, image);
    if (image.isConnected) format.current!.choose(image);
    setLook((l) => format.current!.look() ?? l);
  };
  const image = look?.image != null ? format.current?.image() : null;

  return (
    <>
      <BarView
        look={look}
        panel={panel}
        onRun={run}
        onPanel={toggle}
        onLink={onLink}
        onImage={() => picker.current?.click()}
      />
      <input
        ref={picker}
        type="file"
        accept={PICTURES}
        multiple
        hidden
        onChange={(e) => {
          void insert([...(e.target.files ?? [])]);
          e.target.value = '';
        }}
      />
      {(panel || look?.image != null) && (
        <div
          className="toolbar-panel"
          onKeyDown={(e) => {
            if (e.key !== 'Escape' || !panel) return;
            e.stopPropagation();
            setPanel(null);
          }}
        >
          {panel === 'color' && (
            <Colors
              list={TINTS}
              automatic={tr`Automatico`}
              onPick={(c) => {
                run((f) => f.color(c));
                setPanel(null);
              }}
            />
          )}
          {panel === 'marker' && (
            <Colors
              list={MARKERS}
              automatic={tr`Nessuno`}
              onPick={(c) => {
                run((f) => f.marker(c));
                setPanel(null);
              }}
            />
          )}
          {panel === 'table' && (
            <Tables
              inside={!!look?.table}
              onInsert={(r, c) => {
                run((f) => f.table(r, c));
                setPanel(null);
              }}
              onChange={(w) => run((f) => f.changeTable(w))}
            />
          )}
          {!panel && look?.image != null && (
            <PicturePanel
              width={look.image}
              widths={photos?.widths ?? WIDTHS}
              place={image && editor.current ? placeOf(editor.current, image) : 'left'}
              alt={image?.alt ?? ''}
              onWidth={(n) => run((f) => f.resize(n))}
              onPlace={(to) => onPicture((root, i) => place(root, i, to))}
              onAlt={(t) =>
                onPicture((root, i) => {
                  i.alt = t;
                  root.dispatchEvent(new Event('input', { bubbles: true }));
                })
              }
              onLink={() => {
                format.current?.restore();
                onLink();
              }}
              onRemove={() => {
                onPicture(removePicture);
                setLook((l) => l && { ...l, image: null });
              }}
            />
          )}
        </div>
      )}
    </>
  );
}

interface BarProps {
  look: Look | null;
  panel: Panel | null;
  onRun: (what: (f: Formatting) => void) => void;
  onPanel: (p: Panel) => void;
  onLink: () => void;
  onImage: () => void;
}

export function BarView({ look, panel, onRun, onPanel, onLink, onImage }: BarProps) {
  const align = (to: Align) => ({ on: look?.align === to && to !== 'left', onRun: () => onRun((f) => f.align(to)) });
  return (
    <div className="toolbar" role="toolbar" aria-label={tr`Formattazione`}>
      <select
        title={tr`Carattere`}
        aria-label={tr`Carattere`}
        value={look?.font ?? ''}
        onChange={(e) => {
          const v = e.target.value;
          onRun((f) => f.font(v));
        }}
      >
        <option value="">{tr`Carattere normale`}</option>
        {Object.entries(FONTS).map(([name, family]) => (
          <option key={name} value={name} style={{ fontFamily: family }}>
            {name}
          </option>
        ))}
      </select>
      <Size current={look?.size ?? null} onPick={(n) => onRun((f) => f.size(n))} />
      <select
        title={tr`Titolo`}
        aria-label={tr`Titolo`}
        value={look?.block ?? 'text'}
        onChange={(e) => {
          const v = e.target.value as Block;
          onRun((f) => f.block(v));
        }}
      >
        <option value="text">{tr`Testo normale`}</option>
        <option value="h1">{tr`Titolo grande`}</option>
        <option value="h2">{tr`Titolo medio`}</option>
      </select>
      <span className="sep" />
      <Tool title={tr`Grassetto`} cmd="bold" on={look?.bold}>
        <Bold size={15} />
      </Tool>
      <Tool title={tr`Corsivo`} cmd="italic" on={look?.italic}>
        <Italic size={15} />
      </Tool>
      <Tool title={tr`Sottolineato`} cmd="underline" on={look?.underline}>
        <Underline size={15} />
      </Tool>
      <Tool title={tr`Barrato`} cmd="strikeThrough" on={look?.strike}>
        <Strikethrough size={15} />
      </Tool>
      <Tool title={tr`Colore del testo`} on={panel === 'color'} onRun={() => onPanel('color')}>
        <Baseline size={15} />
      </Tool>
      <Tool title={tr`Evidenziatore`} on={panel === 'marker'} onRun={() => onPanel('marker')}>
        <Highlighter size={15} />
      </Tool>
      <span className="sep" />
      <Tool title={tr`Allinea a sinistra`} {...align('left')}>
        <TextAlignStart size={15} />
      </Tool>
      <Tool title={tr`Centra`} {...align('center')}>
        <TextAlignCenter size={15} />
      </Tool>
      <Tool title={tr`Allinea a destra`} {...align('right')}>
        <TextAlignEnd size={15} />
      </Tool>
      <Tool title={tr`Giustifica`} {...align('justify')}>
        <TextAlignJustify size={15} />
      </Tool>
      <Tool title={tr`Riduci il rientro`} onRun={() => onRun((f) => f.indent(false))}>
        <ListIndentDecrease size={15} />
      </Tool>
      <Tool title={tr`Aumenta il rientro`} onRun={() => onRun((f) => f.indent(true))}>
        <ListIndentIncrease size={15} />
      </Tool>
      <span className="sep" />
      <Tool title={tr`Elenco puntato`} cmd="insertUnorderedList">
        <List size={15} />
      </Tool>
      <Tool title={tr`Elenco numerato`} cmd="insertOrderedList">
        <ListOrdered size={15} />
      </Tool>
      <Tool title={tr`Citazione`} cmd="formatBlock" arg="blockquote">
        <Quote size={15} />
      </Tool>
      <Tool title={tr`Link`} onRun={onLink}>
        <Link size={15} />
      </Tool>
      <Tool title={tr`Immagine nel testo`} onRun={onImage}>
        <Image size={15} />
      </Tool>
      <Tool title={tr`Tabella`} on={panel === 'table' || look?.table} onRun={() => onPanel('table')}>
        <Table size={15} />
      </Tool>
      <Tool title={tr`Linea`} onRun={() => onRun((f) => f.line())}>
        <SeparatorHorizontal size={15} />
      </Tool>
      <span className="sep" />
      <Tool title={tr`Togli formattazione`} cmd="removeFormat">
        <RemoveFormatting size={15} />
      </Tool>
    </div>
  );
}

/** A number to type, with the usual ones to choose from and a step up or down. */
function Size({ current, onPick }: { current: number | null; onPick: (n: number) => void }) {
  const [typed, setTyped] = useState<string | null>(null);
  const commit = () => {
    const n = typed === null ? null : readSize(typed);
    setTyped(null);
    if (n !== null && n !== current) onPick(n);
  };
  const step = (by: number) => current !== null && onPick(Math.min(LARGEST, Math.max(SMALLEST, current + by)));
  return (
    <span className="toolbar-size">
      <Tool title={tr`Testo più piccolo`} onRun={() => step(-1)}>
        <Minus size={13} />
      </Tool>
      <input
        list="posta-sizes"
        inputMode="numeric"
        title={tr`Grandezza del testo`}
        aria-label={tr`Grandezza del testo`}
        value={typed ?? current ?? ''}
        onFocus={(e) => e.target.select()}
        onChange={(e) => setTyped(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && !e.ctrlKey && !e.metaKey) {
            e.preventDefault();
            commit();
          }
        }}
      />
      <datalist id="posta-sizes">
        {SIZES.map((n) => (
          <option key={n} value={n} />
        ))}
      </datalist>
      <Tool title={tr`Testo più grande`} onRun={() => step(1)}>
        <Plus size={13} />
      </Tool>
    </span>
  );
}

export function Colors({
  list,
  automatic,
  onPick,
}: {
  list: string[];
  automatic: string;
  onPick: (c: string | null) => void;
}) {
  return (
    <>
      <button className="btn" type="button" onClick={() => onPick(null)}>
        {automatic}
      </button>
      {list.map((c) => (
        <button
          key={c}
          type="button"
          className="swatch"
          style={{ '--swatch': c } as CSSProperties}
          title={c}
          aria-label={c}
          onClick={() => onPick(c)}
        />
      ))}
      <label className="btn">
        {tr`Altro…`}
        {/* Only at the end: while one moves over the palette nothing changes yet. */}
        <input
          type="color"
          defaultValue={list[0]}
          ref={(e) => {
            if (e) e.onchange = () => onPick(e.value);
          }}
        />
      </label>
    </>
  );
}

export function Tables({
  inside,
  onInsert,
  onChange,
}: {
  inside: boolean;
  onInsert: (rows: number, columns: number) => void;
  onChange: (w: TableChange) => void;
}) {
  const [[r, c], setOver] = useState([0, 0]);
  const changes: [TableChange, string][] = [
    ['row+', tr`Aggiungi riga`],
    ['column+', tr`Aggiungi colonna`],
    ['row-', tr`Togli riga`],
    ['column-', tr`Togli colonna`],
    ['table-', tr`Togli tabella`],
  ];
  if (inside)
    return changes.map(([w, t]) => (
      <button key={w} className="btn" type="button" onMouseDown={(e) => e.preventDefault()} onClick={() => onChange(w)}>
        {t}
      </button>
    ));
  return (
    <>
      <div className="table-grid" onMouseLeave={() => setOver([0, 0])}>
        {Array.from(
          { length: ROWS * COLUMNS },
          (_, n) => [Math.floor(n / COLUMNS) + 1, (n % COLUMNS) + 1] as const,
        ).map(([y, x]) => (
          <button
            key={`${y} ${x}`}
            type="button"
            className={y <= r && x <= c ? 'on' : ''}
            aria-label={tr`Tabella di ${y} righe e ${x} colonne`}
            onMouseEnter={() => setOver([y, x])}
            onFocus={() => setOver([y, x])}
            onClick={() => onInsert(y, x)}
          />
        ))}
      </div>
      <span className="muted">{r ? `${r} × ${c}` : tr`Scegli righe e colonne`}</span>
    </>
  );
}
