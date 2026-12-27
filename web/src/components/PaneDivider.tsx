import { useRef, type KeyboardEvent, type PointerEvent } from 'react';
import { tr } from '../language';
import { entro, LIMITI, provaLarghezza, scegliLarghezza, useLarghezze, type Riquadro } from '../paneWidths';
import { daSchermo } from '../uiSize';

const PASSO = 16;

/** The edge to drag between two panes. Double click: back to the usual width. */
export function Separatore({ quale }: { quale: Riquadro }) {
  const larga = useLarghezze()[quale];
  const giro = useRef<{ x: number; da: number; px: number } | null>(null);
  const adesso = () => daSchermo(document.querySelector(quale === 'menu' ? '.app > .sidebar' : '.app > .list')?.getBoundingClientRect().width ?? 0) || LIMITI[quale].min;
  const giu = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button) return;
    e.preventDefault();
    // Captured, or the message's own frame would swallow the movement.
    e.currentTarget.setPointerCapture(e.pointerId);
    const da = adesso();
    giro.current = { x: e.clientX, da, px: da };
  };
  const muove = (e: PointerEvent) => {
    const g = giro.current;
    if (!g) return;
    g.px = g.da + daSchermo(e.clientX - g.x);
    if (g.px !== g.da) provaLarghezza(quale, g.px);
  };
  const lascia = () => {
    const g = giro.current;
    giro.current = null;
    if (g && g.px !== g.da) scegliLarghezza(quale, g.px);
  };
  const tasto = (e: KeyboardEvent) => {
    const di = { ArrowLeft: -PASSO, ArrowRight: PASSO }[e.key];
    if (!di) return;
    e.preventDefault();
    e.stopPropagation();
    scegliLarghezza(quale, adesso() + di);
  };
  return (
    <div
      className={`separatore dopo-${quale}`}
      role="separator"
      aria-orientation="vertical"
      aria-label={quale === 'menu' ? tr`Larghezza del menu` : tr`Larghezza dell’elenco`}
      aria-valuemin={LIMITI[quale].min}
      aria-valuemax={LIMITI[quale].max}
      aria-valuenow={larga === undefined ? undefined : entro(quale, larga)}
      title={tr`Trascina per cambiare la larghezza. Doppio clic: torna com’era.`}
      tabIndex={0}
      onPointerDown={giu}
      onPointerMove={muove}
      onPointerUp={lascia}
      onLostPointerCapture={lascia}
      onDoubleClick={() => scegliLarghezza(quale, null)}
      onKeyDown={tasto}
    />
  );
}
