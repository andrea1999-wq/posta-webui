/**
 * Adapts a designed message (newsletters, notices) to the dark theme: light backgrounds become dark, dark
 * text becomes light, and buttons and brands keep their hue. Pure functions, no DOM.
 *
 * Takes the HTML already cleaned by the server and only touches colours inside attributes and CSS: what it
 * writes is always a colour, so it can't add elements or addresses.
 */

const NAMES = new Map(
  (
    'aliceblue f0f8ff antiquewhite faebd7 aqua 00ffff aquamarine 7fffd4 azure f0ffff beige f5f5dc bisque ffe4c4 black 000000 blanchedalmond ffebcd ' +
    'blue 0000ff blueviolet 8a2be2 brown a52a2a burlywood deb887 cadetblue 5f9ea0 chartreuse 7fff00 chocolate d2691e coral ff7f50 cornflowerblue 6495ed ' +
    'cornsilk fff8dc crimson dc143c cyan 00ffff darkblue 00008b darkcyan 008b8b darkgoldenrod b8860b darkgray a9a9a9 darkgreen 006400 darkgrey a9a9a9 ' +
    'darkkhaki bdb76b darkmagenta 8b008b darkolivegreen 556b2f darkorange ff8c00 darkorchid 9932cc darkred 8b0000 darksalmon e9967a darkseagreen 8fbc8f ' +
    'darkslateblue 483d8b darkslategray 2f4f4f darkslategrey 2f4f4f darkturquoise 00ced1 darkviolet 9400d3 deeppink ff1493 deepskyblue 00bfff ' +
    'dimgray 696969 dimgrey 696969 dodgerblue 1e90ff firebrick b22222 floralwhite fffaf0 forestgreen 228b22 fuchsia ff00ff gainsboro dcdcdc ' +
    'ghostwhite f8f8ff gold ffd700 goldenrod daa520 gray 808080 green 008000 greenyellow adff2f grey 808080 honeydew f0fff0 hotpink ff69b4 indianred cd5c5c ' +
    'indigo 4b0082 ivory fffff0 khaki f0e68c lavender e6e6fa lavenderblush fff0f5 lawngreen 7cfc00 lemonchiffon fffacd lightblue add8e6 lightcoral f08080 ' +
    'lightcyan e0ffff lightgoldenrodyellow fafad2 lightgray d3d3d3 lightgreen 90ee90 lightgrey d3d3d3 lightpink ffb6c1 lightsalmon ffa07a ' +
    'lightseagreen 20b2aa lightskyblue 87cefa lightslategray 778899 lightslategrey 778899 lightsteelblue b0c4de lightyellow ffffe0 lime 00ff00 ' +
    'limegreen 32cd32 linen faf0e6 magenta ff00ff maroon 800000 mediumaquamarine 66cdaa mediumblue 0000cd mediumorchid ba55d3 mediumpurple 9370db ' +
    'mediumseagreen 3cb371 mediumslateblue 7b68ee mediumspringgreen 00fa9a mediumturquoise 48d1cc mediumvioletred c71585 midnightblue 191970 ' +
    'mintcream f5fffa mistyrose ffe4e1 moccasin ffe4b5 navajowhite ffdead navy 000080 oldlace fdf5e6 olive 808000 olivedrab 6b8e23 orange ffa500 ' +
    'orangered ff4500 orchid da70d6 palegoldenrod eee8aa palegreen 98fb98 paleturquoise afeeee palevioletred db7093 papayawhip ffefd5 peachpuff ffdab9 ' +
    'peru cd853f pink ffc0cb plum dda0dd powderblue b0e0e6 purple 800080 rebeccapurple 663399 red ff0000 rosybrown bc8f8f royalblue 4169e1 ' +
    'saddlebrown 8b4513 salmon fa8072 sandybrown f4a460 seagreen 2e8b57 seashell fff5ee sienna a0522d silver c0c0c0 skyblue 87ceeb slateblue 6a5acd ' +
    'slategray 708090 slategrey 708090 snow fffafa springgreen 00ff7f steelblue 4682b4 tan d2b48c teal 008080 thistle d8bfd8 tomato ff6347 turquoise 40e0d0 ' +
    'violet ee82ee wheat f5deb3 white ffffff whitesmoke f5f5f5 yellow ffff00 yellowgreen 9acd32'
  )
    .split(' ')
    .reduce<[string, string][]>((l, x, i, t) => (i % 2 ? [...l, [t[i - 1]!, x]] : l), []),
);

type Rgba = [number, number, number, number];
type ColorUse = 'fondo' | 'testo' | 'bordo';

const clamp = (n: number, a = 0, b = 1) => Math.min(b, Math.max(a, n));

/** A CSS colour as red, green, blue and opacity between 0 and 1; null if it isn't one or depends on context. */
export function readColor(s: string): Rgba | null {
  const t = s.trim().toLowerCase();
  const h = t.startsWith('#') ? t.slice(1) : NAMES.get(t);
  if (h !== undefined) {
    if (!/^(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/.test(h)) return null;
    const c = h.length < 6 ? [...h].map((x) => x + x) : h.match(/../g)!;
    const [r, g, b, a = 1] = c.map((x) => parseInt(x, 16) / 255);
    return [r!, g!, b!, a];
  }
  const f = /^(rgb|hsl)a?\(([^()]*)\)$/.exec(t);
  if (!f) return null;
  const v = f[2]!.split(/[\s,/]+/).filter(Boolean);
  const n = v.map((x) => parseFloat(x));
  if (n.length < 3 || n.length > 4 || n.some((x) => !Number.isFinite(x))) return null;
  const a = v[3] === undefined ? 1 : clamp(v[3].endsWith('%') ? n[3]! / 100 : n[3]!);
  if (f[1] === 'rgb') {
    const [r, g, b] = n.slice(0, 3).map((x, i) => clamp(v[i]!.endsWith('%') ? x / 100 : x / 255));
    return [r!, g!, b!, a];
  }
  const [q, sat, l] = [n[0]!, clamp(n[1]! / 100), clamp(n[2]! / 100)];
  const k = (i: number) => {
    const m = (((i + q / 30) % 12) + 12) % 12;
    return l - sat * Math.min(l, 1 - l) * Math.max(-1, Math.min(m - 3, 9 - m, 1));
  };
  return [k(0), k(8), k(4), a];
}

// OKLab: here "light" means light to the eye, so yellow counts as light and blue as dark.
const linear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const curve = (c: number) => (c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055);
function inLab([r0, g0, b0]: Rgba): [number, number, number] {
  const [r, g, b] = [linear(r0), linear(g0), linear(b0)];
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}
function daLab(L: number, A: number, B: number, a: number): string {
  const l = (L + 0.3963377774 * A + 0.2158037573 * B) ** 3;
  const m = (L - 0.1055613458 * A - 0.0638541728 * B) ** 3;
  const s = (L - 0.0894841775 * A - 1.291485548 * B) ** 3;
  const [r, g, b] = [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ].map((c) => Math.round(clamp(curve(Math.max(0, c))) * 255));
  return a >= 1
    ? `#${[r!, g!, b!].map((x) => x.toString(16).padStart(2, '0')).join('')}`
    : `rgba(${r}, ${g}, ${b}, ${+a.toFixed(3)})`;
}

export interface Tints {
  /** Background and text of the dark theme: the message's white and black become these. */
  background: string;
  text: string;
}

export function darken(color: string, usage: ColorUse, t: Tints): string {
  const c = readColor(color);
  if (!c || c[3] === 0) return color;
  const [L, A, B] = inLab(c);
  const interpolate = (from: number, a: number, x: number, y: number) => x + ((L - from) / (a - from)) * (y - x);
  if (usage === 'testo') {
    if (L >= 0.75) return color;
    const [T, TA, TB] = inLab(readColor(t.text) ?? [0.91, 0.93, 0.96, 1]);
    // Black and greys take the theme's hue; colours stay themselves, only lighter.
    const grey = Math.hypot(A, B) < 0.03;
    return daLab(interpolate(0, 0.75, T, 0.75), grey ? TA : A * 0.8, grey ? TB : B * 0.8, c[3]);
  }
  const [F, FA, FB] = inLab(readColor(t.background) ?? [0.106, 0.125, 0.165, 1]);
  const grey = Math.hypot(A, B) < 0.02;
  if (usage === 'bordo')
    return L <= 0.5 && !grey
      ? color
      : daLab(L <= 0.5 ? 0.5 : interpolate(0.5, 1, 0.5, F + 0.12), grey ? FA : A * 0.6, grey ? FB : B * 0.6, c[3]);
  if (L <= 0.55) return color;
  const howMuch = L > 0.9 ? 0.5 : 0.8;
  return daLab(interpolate(0.55, 1, 0.5, F), grey ? FA : A * howMuch, grey ? FB : B * howMuch, c[3]);
}

const PROPERTY =
  /(^|[;{\s])(color|-webkit-text-fill-color|background(?:-color|-image)?|border(?:-(?:top|right|bottom|left))?(?:-color)?|outline(?:-color)?|text-decoration(?:-color)?)(\s*:)([^;{}]+)/gi;
/**
 * Shops multiply product photos into their light box, to hide the white border, and undo it only in their own dark
 * rules, which are switched off here: on a dark background the photo would turn black.
 */
const DARKENING_BLEND = /(^|[;{\s])(mix-blend-mode\s*:)\s*(?:multiply|darken|color-burn)(?![\w-])/gi;
const PIECES = /#[0-9a-f]{3,8}(?![\w-])|(?<![\w-])(?:rgb|hsl)a?\([^()]*\)|(?<![\w#.-])[a-z]+(?![\w(-])/gi;

/**
 * Sets the url(…) aside: there are no colours inside an image, and it can weigh tens of MB. Scanned by
 * hand, always forwards: a regular expression on a message made on purpose might never end.
 */
function withoutAddresses(css: string): { css: string; remove: string[] } {
  const remove: string[] = [];
  let out = '';
  let from = 0;
  const start = /url\(\s*/gi;
  for (let m; (m = start.exec(css));) {
    let i = start.lastIndex;
    const q = css[i];
    if (q === '"' || q === "'") {
      i = css.indexOf(q, i + 1);
      if (i < 0) break;
    }
    const end = css.indexOf(')', i);
    if (end < 0) break;
    out += css.slice(from, m.index) + `\u0000${remove.length}\u0000`;
    remove.push(css.slice(m.index, end + 1));
    start.lastIndex = from = end + 1;
  }
  return { css: out + css.slice(from), remove };
}

/** CSS declarations: a style attribute or a whole sheet. */
export function darkenCss(css: string, t: Tints): string {
  const s = withoutAddresses(css.replaceAll('\u0000', ''));
  return s.css
    .replace(PROPERTY, (_, before: string, name: string, points: string, value: string) => {
      const p = name.toLowerCase();
      const usage: ColorUse = p.startsWith('background') ? 'fondo' : /^(?:border|outline)/.test(p) ? 'bordo' : 'testo';
      // A background image darkens with the background under it, or the lightened text would vanish.
      const backdrop = usage === 'fondo' && value.includes('\u0000') ? ';background-blend-mode:multiply' : '';
      return before + name + points + value.replace(PIECES, (x) => darken(x, usage, t)) + backdrop;
    })
    .replace(DARKENING_BLEND, '$1$2normal')
    .replace(/\u0000(\d+)\u0000/g, (_, n: string) => s.remove[Number(n)]!);
}

/** Colours written in elements: style, bgcolor and font's color. Here too scanning only goes forwards. */
export function darkenHtml(html: string, t: Tints): string {
  let out = '';
  let from = 0;
  const element = /<[a-z]/gi;
  const attribute = /\s([^\s<>"=]+)="|>/g;
  while (element.exec(html)) {
    attribute.lastIndex = element.lastIndex;
    for (let a; (a = attribute.exec(html));) {
      if (a[1] === undefined) break;
      const start = attribute.lastIndex;
      const end = html.indexOf('"', start);
      if (end < 0) return out + html.slice(from);
      attribute.lastIndex = end + 1;
      const n = a[1].toLowerCase();
      if (n !== 'style' && n !== 'bgcolor' && n !== 'color') continue;
      const v = html.slice(start, end);
      // In old HTML the hash sign is often missing.
      const c = /^[0-9a-f]{6}$/i.test(v.trim()) ? `#${v.trim()}` : v;
      out +=
        html.slice(from, start) + (n === 'style' ? darkenCss(v, t) : darken(c, n === 'color' ? 'testo' : 'fondo', t));
      from = end;
    }
    if (attribute.lastIndex === 0) break;
    element.lastIndex = attribute.lastIndex;
  }
  return out + html.slice(from);
}
