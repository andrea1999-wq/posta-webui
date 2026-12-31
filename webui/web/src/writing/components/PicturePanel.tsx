import { Link, TextAlignCenter, TextAlignEnd, TextAlignStart, TextWrap, Trash2 } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { tr } from '../../core/language';
import type { Place } from '../pictures';
import { Tool } from './ComposerParts';

interface Props {
  width: number;
  widths: number[];
  place: Place;
  alt: string;
  onWidth: (n: number | null) => void;
  onPlace: (p: Place) => void;
  onAlt: (t: string) => void;
  onLink: () => void;
  onRemove: () => void;
}

/** Below the bar, while a picture is chosen. */
export function PicturePanel({ width, widths, place, alt, onWidth, onPlace, onAlt, onLink, onRemove }: Props) {
  const places: [Place, string, ReactNode][] = [
    ['left', tr`Su una riga sua, a sinistra`, <TextAlignStart size={15} />],
    ['center', tr`Su una riga sua, al centro`, <TextAlignCenter size={15} />],
    ['right', tr`Su una riga sua, a destra`, <TextAlignEnd size={15} />],
    ['wrapLeft', tr`A sinistra, con il testo intorno`, <TextWrap size={15} />],
    ['wrapRight', tr`A destra, con il testo intorno`, <TextWrap size={15} style={{ transform: 'scaleX(-1)' }} />],
  ];
  return (
    <>
      <span className="picture-places" role="group" aria-label={tr`Posizione dell’immagine`}>
        {places.map(([p, title, icon]) => (
          <Tool key={p} title={title} on={p === place} onRun={() => onPlace(p)}>
            {icon}
          </Tool>
        ))}
      </span>
      <Width current={width} widths={widths} onPick={onWidth} />
      <Alt key={alt} current={alt} onPick={onAlt} />
      <Tool title={tr`Link`} onRun={onLink}>
        <Link size={15} />
      </Tool>
      <Tool title={tr`Togli immagine`} onRun={onRemove}>
        <Trash2 size={15} />
      </Tool>
      <span className="muted">{tr`Tira gli angoli per ridimensionarla, trascinala per spostarla.`}</span>
    </>
  );
}

export function Width({
  current,
  widths,
  onPick,
}: {
  current: number;
  widths: number[];
  onPick: (n: number | null) => void;
}) {
  const [typed, setTyped] = useState<string | null>(null);
  const commit = () => {
    const n = Math.round(Number(typed));
    if (typed && n >= 10 && n <= 2000 && n !== current) onPick(n);
    setTyped(null);
  };
  return (
    <>
      {widths.map((n) => (
        <button key={n} className={`btn ${n === current ? 'primary' : ''}`} type="button" onClick={() => onPick(n)}>
          {n}
        </button>
      ))}
      <input
        className="input"
        inputMode="numeric"
        title={tr`Larghezza dell’immagine`}
        aria-label={tr`Larghezza dell’immagine`}
        value={typed ?? current}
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
      <button className="btn" type="button" onClick={() => onPick(null)}>{tr`Originale`}</button>
    </>
  );
}
/** Read where pictures are off, and aloud to those who can't see them. */
function Alt({ current, onPick }: { current: string; onPick: (t: string) => void }) {
  const [typed, setTyped] = useState(current);
  return (
    <input
      className="input picture-alt"
      title={tr`Descrizione, per chi non vede l’immagine`}
      aria-label={tr`Descrizione, per chi non vede l’immagine`}
      placeholder={tr`Descrizione`}
      maxLength={200}
      value={typed}
      onChange={(e) => setTyped(e.target.value)}
      onBlur={() => typed !== current && onPick(typed.trim())}
    />
  );
}
