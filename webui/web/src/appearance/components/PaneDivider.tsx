import { useRef, type KeyboardEvent, type PointerEvent } from 'react';
import { tr } from '../../core/language';
import { within, LIMITS, tryWidth, chooseWidth, useWidths, type Pane } from '../paneWidths';
import { fromScreen } from '../uiSize';

const STEP = 16;

/** The edge to drag between two panes. Double click: back to the usual width. */
export function Separator({ which }: { which: Pane }) {
  const width = useWidths()[which];
  const dragState = useRef<{ x: number; from: number; px: number } | null>(null);
  const currentWidth = () =>
    document.querySelector<HTMLElement>(which === 'menu' ? '.app > .sidebar' : '.app > .list')?.offsetWidth ??
    LIMITS[which].min;
  const down = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button) return;
    e.preventDefault();
    // Captured, or the message's own frame would swallow the movement.
    e.currentTarget.setPointerCapture(e.pointerId);
    const from = currentWidth();
    dragState.current = { x: e.clientX, from, px: from };
  };
  const moves = (e: PointerEvent) => {
    const g = dragState.current;
    if (!g) return;
    g.px = g.from + fromScreen(e.clientX - g.x);
    if (g.px !== g.from) tryWidth(which, g.px);
  };
  const leave = () => {
    const g = dragState.current;
    dragState.current = null;
    if (g && g.px !== g.from) chooseWidth(which, g.px);
  };
  const onKey = (e: KeyboardEvent) => {
    const delta = { ArrowLeft: -STEP, ArrowRight: STEP }[e.key];
    if (!delta) return;
    e.preventDefault();
    e.stopPropagation();
    chooseWidth(which, currentWidth() + delta);
  };
  return (
    <div
      className={`separatore dopo-${which}`}
      role="separator"
      aria-orientation="vertical"
      aria-label={which === 'menu' ? tr`Larghezza del menu` : tr`Larghezza dell’elenco`}
      aria-valuemin={LIMITS[which].min}
      aria-valuemax={LIMITS[which].max}
      aria-valuenow={width === undefined ? undefined : within(which, width)}
      title={tr`Trascina per cambiare la larghezza. Doppio clic: torna com’era.`}
      tabIndex={0}
      onPointerDown={down}
      onPointerMove={moves}
      onPointerUp={leave}
      onLostPointerCapture={leave}
      onDoubleClick={() => chooseWidth(which, null)}
      onKeyDown={onKey}
    />
  );
}
