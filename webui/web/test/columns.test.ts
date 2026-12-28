import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cambiaColonne, colonneValide, scegliColonne, soloUno, tastoQui } from '../src/appearance/columns';
import { TastoColonne } from '../src/appearance/components/ColumnsButton';

describe('due o tre colonne', () => {
  const memoria = new Map<string, string>();
  beforeEach(() => vi.stubGlobal('localStorage', { getItem: (k: string) => memoria.get(k) ?? null, setItem: (k: string, v: string) => void memoria.set(k, v) }));
  afterEach(() => vi.unstubAllGlobals());
  it('con due si vede o l\'elenco o il messaggio; il calendario non cambia', () => {
    expect([soloUno('tre', false, true), soloUno('due', false, false), soloUno('due', false, true), soloUno('due', true, false)]).toEqual([undefined, 'elenco', 'messaggio', undefined]);
  });
  it('di serie sono tre, anche con un valore sconosciuto', () => {
    expect([null, '', 'quattro', 'tre', 'due'].map(colonneValide)).toEqual(['tre', 'tre', 'tre', 'tre', 'due']);
  });
  it('il tasto vale per il momento, la scelta delle impostazioni resta', () => {
    scegliColonne('due');
    cambiaColonne();
    expect(memoria.get('posta-colonne')).toBe('due');
  });
  it('affiancati, il tasto sta solo sopra l\'elenco; nel messaggio c\'è quando l\'elenco è nascosto', () => {
    expect([tastoQui('tre', false), tastoQui('tre', true), tastoQui('due', false), tastoQui('due', true)]).toEqual([true, false, true, true]);
    expect(renderToStaticMarkup(createElement(TastoColonne, { nelMessaggio: true }))).toBe('');
  });
  it('il tasto dice che cosa fa', () => {
    expect(renderToStaticMarkup(createElement(TastoColonne))).toContain('Nascondi l&#x27;elenco accanto al messaggio');
  });
});
