import { describe, expect, it } from 'vitest';
import { readColor, darken, darkenCss, darkenHtml } from '../../shared/darkMode';
import { buildSrcdoc } from '../../shared/srcdoc';

const t = { background: '#1b202a', text: '#e9edf6' };
const luminance = (c: string) => {
  const [r, g, b] = readColor(c)!.map((x) => (x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4)) as [
    number,
    number,
    number,
    number,
  ];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (a: string, b: string) => {
  const [x, y] = [luminance(a), luminance(b)].sort((m, n) => n - m) as [number, number];
  return (x + 0.05) / (y + 0.05);
};

describe('messaggi impaginati con il tema scuro', () => {
  it('riconosce i modi di scrivere un colore', () => {
    expect(readColor('#fff')).toEqual([1, 1, 1, 1]);
    expect(readColor('White')).toEqual([1, 1, 1, 1]);
    expect(readColor('rgb(255 0 0 / 50%)')).toEqual([1, 0, 0, 0.5]);
    expect(readColor('rgba(0,0,255,.2)')).toEqual([0, 0, 1, 0.2]);
    expect(readColor('hsl(120, 100%, 50%)')!.map((x) => +x.toFixed(3))).toEqual([0, 1, 0, 1]);
    for (const no of ['inherit', 'transparent', 'currentcolor', '#12', 'rgb(1,2)', 'var(--x)', 'solid'])
      expect(readColor(no)).toBeNull();
  });

  it('il bianco diventa il fondo del tema e il nero il suo testo', () => {
    expect(contrast(darken('#ffffff', 'fondo', t), t.background)).toBeLessThan(1.03);
    expect(contrast(darken('#000', 'testo', t), t.text)).toBeLessThan(1.03);
  });

  it('le scritte restano leggibili sui fondi più usati', () => {
    for (const [written, background] of [
      ['#202124', '#fff'],
      ['#5f6368', '#f8f9fa'],
      ['#666', '#f4f4f4'],
      ['#4285f4', '#fff'],
      ['#333', '#fff3cd'],
      ['#000', '#ffff00'],
      ['#fff', '#0b57d0'],
      ['#fff', '#1f6b3a'],
      ['#c5221f', '#fce8e6'],
      ['navy', 'white'],
      ['#fff', '#111'],
    ] as const) {
      expect(
        contrast(darken(written, 'testo', t), darken(background, 'fondo', t)),
        `${written} su ${background}`,
      ).toBeGreaterThan(4);
    }
  });

  it('pulsanti e fondi già scuri non cambiano', () => {
    expect(darkenCss('background:#0b57d0;color:#ffffff', t)).toBe('background:#0b57d0;color:#ffffff');
    expect(darkenCss('background-color:#111', t)).toBe('background-color:#111');
  });

  it('cambia solo i colori, non selettori, misure o indirizzi', () => {
    expect(darkenCss('a:hover{padding:0}.red #fff{margin:0 auto}', t)).toBe(
      'a:hover{padding:0}.red #fff{margin:0 auto}',
    );
    const o = darkenCss('.a{background:#fff url("data:image/png;base64,color:red;#fff") no-repeat}', t);
    expect(o).toContain('url("data:image/png;base64,color:red;#fff") no-repeat');
    expect(o).toContain('background-blend-mode:multiply');
    expect(o).not.toContain('background:#fff');
    expect(darkenCss('border:1px solid #dadce0', t)).toMatch(/^border:1px solid #[0-9a-f]{6}$/);
  });

  it('la foto di un prodotto non si fonde con il fondo scuro', () => {
    expect(darkenHtml('<img style="width:90px;mix-blend-mode: multiply">', t)).toBe(
      '<img style="width:90px;mix-blend-mode:normal">',
    );
    expect(darkenCss('.a{mix-blend-mode:multiply!important}.b{mix-blend-mode:screen}', t)).toBe(
      '.a{mix-blend-mode:normal!important}.b{mix-blend-mode:screen}',
    );
  });

  it("nell'HTML tocca solo gli attributi dei colori", () => {
    const o = darkenHtml(
      '<table bgcolor="ffffff" width="600"><tr><td style="color: #000" title="color:#000 style="><font color="black">scrivi style="color:#000"</font></td></tr></table>',
      t,
    );
    expect(o).toContain('title="color:#000 style="');
    expect(o).toContain('>scrivi style="color:#000"<');
    expect(o).toMatch(/bgcolor="#[0-9a-f]{6}" width="600"/);
    expect(o).not.toMatch(/bgcolor="#?ffffff"|font color="black"|td style="color: #000"/);
  });

  it("il foglio e il tema chiaro lasciano il messaggio com'è", () => {
    const p = { background: t.background, text: t.text, muted: '#999', link: '#8ab4ff', border: '#333' };
    const html = '<td style="background:#ffffff">x</td>';
    for (const mode of ['paper', 'light'] as const)
      expect(buildSrcdoc({ html, css: '.a{color:#000}', mode, designed: true, palette: p })).toContain(html);
    const dark = buildSrcdoc({ html, css: '.a{color:#000}', mode: 'dark', designed: true, palette: p });
    expect(dark).not.toContain('#ffffff">x');
    expect(dark).not.toContain('background-color: transparent !important');
    expect(dark).toContain('Content-Security-Policy');
  });

  it('regge un messaggio enorme o fatto apposta', () => {
    const cases: [string, () => string][] = [
      ['elemento mai chiuso', () => darkenHtml('<a ' + 'x '.repeat(200_000), t)],
      ['parola lunga', () => darkenHtml('<a ' + 'x'.repeat(200_000), t)],
      ['virgolette spaiate', () => darkenHtml('<'.repeat(200_000) + ' style="'.repeat(20_000), t)],
      ['url mai chiusi', () => darkenCss('background:url('.repeat(20_000), t)],
      ['url con virgolette', () => darkenCss('background:url("'.repeat(20_000), t)],
      ['url con spazi', () => darkenCss('background:url(' + ' '.repeat(100_000), t)],
      ['rgb mai chiusi', () => darkenCss('color:' + 'rgb('.repeat(50_000), t)],
      ['fusione mai finita', () => darkenCss('mix-blend-mode' + ' '.repeat(100_000) + 'x', t)],
      ['valore lungo', () => darkenCss('color:' + 'a'.repeat(300_000), t)],
      ['nomi lunghi', () => darkenHtml('<a' + (' ' + 'x'.repeat(50)).repeat(20_000), t)],
      ['spazi dopo il nome', () => darkenCss('color' + ' '.repeat(100_000) + 'x', t)],
      [
        'immagine nel testo',
        () => darkenHtml(`<img src="data:image/png;base64,${'A'.repeat(40_000_000)}" style="color:#000">`, t),
      ],
      [
        'immagine di sfondo',
        () => darkenHtml(`<td style="background:#fff url(data:image/png;base64,${'A'.repeat(40_000_000)})">`, t),
      ],
      [
        'immagine nel foglio',
        () => darkenCss(`.a{background:url("data:image/png;base64,${'A'.repeat(40_000_000)}")}`, t),
      ],
    ];
    for (const [name, run] of cases) {
      const start = Date.now();
      run();
      expect(Date.now() - start, name).toBeLessThan(1000);
    }
  });

  it('una colonna stretta resta larga quanto la sua parola, senza una lettera per riga', () => {
    const p = { background: '#fff', text: '#000', muted: '#777', link: '#00f', border: '#ccc' };
    expect(buildSrcdoc({ html: '<table></table>', css: '', mode: 'light', designed: true, palette: p })).toMatch(
      /th, td \{ overflow-wrap: break-word; \}/,
    );
  });
});
