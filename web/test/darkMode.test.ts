import { describe, expect, it } from 'vitest';
import { leggiColore, scurisci, scurisciCss, scurisciHtml } from '../../shared/darkMode';
import { buildSrcdoc } from '../../shared/srcdoc';

const t = { fondo: '#1b202a', testo: '#e9edf6' };
const luce = (c: string) => {
  const [r, g, b] = leggiColore(c)!.map((x) => (x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4)) as [number, number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrasto = (a: string, b: string) => {
  const [x, y] = [luce(a), luce(b)].sort((m, n) => n - m) as [number, number];
  return (x + 0.05) / (y + 0.05);
};

describe('messaggi impaginati con il tema scuro', () => {
  it('riconosce i modi di scrivere un colore', () => {
    expect(leggiColore('#fff')).toEqual([1, 1, 1, 1]);
    expect(leggiColore('White')).toEqual([1, 1, 1, 1]);
    expect(leggiColore('rgb(255 0 0 / 50%)')).toEqual([1, 0, 0, 0.5]);
    expect(leggiColore('rgba(0,0,255,.2)')).toEqual([0, 0, 1, 0.2]);
    expect(leggiColore('hsl(120, 100%, 50%)')!.map((x) => +x.toFixed(3))).toEqual([0, 1, 0, 1]);
    for (const no of ['inherit', 'transparent', 'currentcolor', '#12', 'rgb(1,2)', 'var(--x)', 'solid']) expect(leggiColore(no)).toBeNull();
  });

  it('il bianco diventa il fondo del tema e il nero il suo testo', () => {
    expect(contrasto(scurisci('#ffffff', 'fondo', t), t.fondo)).toBeLessThan(1.03);
    expect(contrasto(scurisci('#000', 'testo', t), t.testo)).toBeLessThan(1.03);
  });

  it('le scritte restano leggibili sui fondi più usati', () => {
    for (const [scritta, fondo] of [['#202124', '#fff'], ['#5f6368', '#f8f9fa'], ['#666', '#f4f4f4'], ['#4285f4', '#fff'], ['#333', '#fff3cd'], ['#000', '#ffff00'], ['#fff', '#0b57d0'], ['#fff', '#1f6b3a'], ['#c5221f', '#fce8e6'], ['navy', 'white'], ['#fff', '#111']] as const) {
      expect(contrasto(scurisci(scritta, 'testo', t), scurisci(fondo, 'fondo', t)), `${scritta} su ${fondo}`).toBeGreaterThan(4);
    }
  });

  it('pulsanti e fondi già scuri non cambiano', () => {
    expect(scurisciCss('background:#0b57d0;color:#ffffff', t)).toBe('background:#0b57d0;color:#ffffff');
    expect(scurisciCss('background-color:#111', t)).toBe('background-color:#111');
  });

  it('cambia solo i colori, non selettori, misure o indirizzi', () => {
    expect(scurisciCss('a:hover{padding:0}.red #fff{margin:0 auto}', t)).toBe('a:hover{padding:0}.red #fff{margin:0 auto}');
    const o = scurisciCss('.a{background:#fff url("data:image/png;base64,color:red;#fff") no-repeat}', t);
    expect(o).toContain('url("data:image/png;base64,color:red;#fff") no-repeat');
    expect(o).toContain('background-blend-mode:multiply');
    expect(o).not.toContain('background:#fff');
    expect(scurisciCss('border:1px solid #dadce0', t)).toMatch(/^border:1px solid #[0-9a-f]{6}$/);
  });

  it('nell\'HTML tocca solo gli attributi dei colori', () => {
    const o = scurisciHtml('<table bgcolor="ffffff" width="600"><tr><td style="color: #000" title="color:#000 style="><font color="black">scrivi style="color:#000"</font></td></tr></table>', t);
    expect(o).toContain('title="color:#000 style="');
    expect(o).toContain('>scrivi style="color:#000"<');
    expect(o).toMatch(/bgcolor="#[0-9a-f]{6}" width="600"/);
    expect(o).not.toMatch(/bgcolor="#?ffffff"|font color="black"|td style="color: #000"/);
  });

  it('il foglio e il tema chiaro lasciano il messaggio com\'è', () => {
    const p = { background: t.fondo, text: t.testo, muted: '#999', link: '#8ab4ff', border: '#333' };
    const html = '<td style="background:#ffffff">x</td>';
    for (const mode of ['paper', 'light'] as const) expect(buildSrcdoc({ html, css: '.a{color:#000}', mode, designed: true, palette: p })).toContain(html);
    const scuro = buildSrcdoc({ html, css: '.a{color:#000}', mode: 'dark', designed: true, palette: p });
    expect(scuro).not.toContain('#ffffff">x');
    expect(scuro).not.toContain('background-color: transparent !important');
    expect(scuro).toContain('Content-Security-Policy');
  });

  it('lo sfondo e il colore scelti dal messaggio vincono sul foglio', () => {
    const p = { background: t.fondo, text: t.testo, muted: '#999', link: '#8ab4ff', border: '#333' };
    for (const mode of ['paper', 'light', 'dark'] as const) {
      const d = buildSrcdoc({ html: 'x', css: 'body{background:#000;color:#fff}', mode, designed: true, palette: p });
      const dopo = d.slice(d.indexOf('body{background:#000;color:#fff}') + 32);
      expect(dopo, mode).not.toMatch(/body[^{}]*\{[^}]*(?:background|color)/);
    }
  });

  it('regge un messaggio enorme o fatto apposta', () => {
    const casi: [string, () => string][] = [
      ['elemento mai chiuso', () => scurisciHtml('<a ' + 'x '.repeat(200_000), t)],
      ['parola lunga', () => scurisciHtml('<a ' + 'x'.repeat(200_000), t)],
      ['virgolette spaiate', () => scurisciHtml('<'.repeat(200_000) + ' style="'.repeat(20_000), t)],
      ['url mai chiusi', () => scurisciCss('background:url('.repeat(20_000), t)],
      ['url con virgolette', () => scurisciCss('background:url("'.repeat(20_000), t)],
      ['url con spazi', () => scurisciCss('background:url(' + ' '.repeat(100_000), t)],
      ['rgb mai chiusi', () => scurisciCss('color:' + 'rgb('.repeat(50_000), t)],
      ['valore lungo', () => scurisciCss('color:' + 'a'.repeat(300_000), t)],
      ['nomi lunghi', () => scurisciHtml('<a' + (' ' + 'x'.repeat(50)).repeat(20_000), t)],
      ['spazi dopo il nome', () => scurisciCss('color' + ' '.repeat(100_000) + 'x', t)],
      ['immagine nel testo', () => scurisciHtml(`<img src="data:image/png;base64,${'A'.repeat(40_000_000)}" style="color:#000">`, t)],
      ['immagine di sfondo', () => scurisciHtml(`<td style="background:#fff url(data:image/png;base64,${'A'.repeat(40_000_000)})">`, t)],
      ['immagine nel foglio', () => scurisciCss(`.a{background:url("data:image/png;base64,${'A'.repeat(40_000_000)}")}`, t)],
    ];
    for (const [nome, fa] of casi) {
      const inizio = Date.now();
      fa();
      expect(Date.now() - inizio, nome).toBeLessThan(1000);
    }
  });

  it('una colonna stretta resta larga quanto la sua parola, senza una lettera per riga', () => {
    const p = { background: '#fff', text: '#000', muted: '#777', link: '#00f', border: '#ccc' };
    expect(buildSrcdoc({ html: '<table></table>', css: '', mode: 'light', designed: true, palette: p })).toMatch(/th, td \{ overflow-wrap: break-word; \}/);
  });
});
