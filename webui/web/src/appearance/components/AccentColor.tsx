import type { AccentColor } from '../../../../shared/types';
import { tr } from '../../core/language';

/** The real colours are in the style sheet, one per theme: here only the swatch's. */
export const COLORS: [AccentColor, string, () => string][] = [
  ['blue', '#0a64f0', () => tr`Blu`],
  ['teal', '#0f7480', () => tr`Ottanio`],
  ['green', '#157a3c', () => tr`Verde`],
  ['orange', '#bd4d08', () => tr`Arancione`],
  ['red', '#d0232e', () => tr`Rosso`],
  ['pink', '#c4257e', () => tr`Rosa`],
  ['purple', '#7442d0', () => tr`Viola`],
  ['graphite', '#525866', () => tr`Grafite`],
];

export function ColorChoice({ value, onChange }: { value: AccentColor; onChange: (c: AccentColor) => void }) {
  return (
    <div className="swatches tinte" role="group" aria-label={tr`Colore`}>
      {COLORS.map(([c, tint, name]) => (
        <button
          type="button"
          key={c}
          className={`swatch ${value === c ? 'on' : ''}`}
          style={{ background: tint }}
          aria-pressed={value === c}
          title={name()}
          aria-label={name()}
          onClick={() => onChange(c)}
        />
      ))}
    </div>
  );
}

/** Posta's mark, in the chosen colour. */
export const Marker = () => (
  <svg className="brand-mark" viewBox="0 0 512 512" aria-hidden="true">
    <rect x="16" y="16" width="480" height="480" rx="112" fill="var(--accent-fill)" />
    <rect x="96" y="144" width="320" height="228" rx="36" fill="#ffffff" />
    <path
      d="M112 178 L256 290 L400 178"
      fill="none"
      stroke="var(--accent-fill)"
      strokeWidth="24"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
    <circle cx="256" cy="286" r="52" fill="var(--accent-fill)" />
    <path d="M256 260 a17 17 0 0 1 9 31.400 l7 25 h-32 l7 -25 a17 17 0 0 1 9 -31.400 z" fill="#ffffff" />
  </svg>
);
