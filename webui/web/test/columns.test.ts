import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { changeColumns, validColumns, chooseColumns, paneOnly, showsColumnsButton } from '../src/appearance/columns';
import { ColumnsButton } from '../src/appearance/components/ColumnsButton';

describe('due o tre colonne', () => {
  const memory = new Map<string, string>();
  beforeEach(() =>
    vi.stubGlobal('localStorage', {
      getItem: (k: string) => memory.get(k) ?? null,
      setItem: (k: string, v: string) => void memory.set(k, v),
    }),
  );
  afterEach(() => vi.unstubAllGlobals());
  it("con due si vede o l'elenco o il messaggio; il calendario non cambia", () => {
    expect([
      paneOnly('tre', false, true),
      paneOnly('due', false, false),
      paneOnly('due', false, true),
      paneOnly('due', true, false),
    ]).toEqual([undefined, 'elenco', 'messaggio', undefined]);
  });
  it('di serie sono tre, anche con un valore sconosciuto', () => {
    expect([null, '', 'quattro', 'tre', 'due'].map(validColumns)).toEqual(['tre', 'tre', 'tre', 'tre', 'due']);
  });
  it('il tasto vale per il momento, la scelta delle impostazioni resta', () => {
    chooseColumns('due');
    changeColumns();
    expect(memory.get('posta-colonne')).toBe('due');
  });
  it("affiancati, il tasto sta solo sopra l'elenco; nel messaggio c'è quando l'elenco è nascosto", () => {
    expect([
      showsColumnsButton('tre', false),
      showsColumnsButton('tre', true),
      showsColumnsButton('due', false),
      showsColumnsButton('due', true),
    ]).toEqual([true, false, true, true]);
    expect(renderToStaticMarkup(createElement(ColumnsButton, { inMessage: true }))).toBe('');
  });
  it('il tasto dice che cosa fa', () => {
    expect(renderToStaticMarkup(createElement(ColumnsButton))).toContain('Nascondi l&#x27;elenco accanto al messaggio');
  });
});
