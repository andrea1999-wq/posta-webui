// Regenerates the icons. The drawing is an envelope closed by a seal with a keyhole.
// The rasterizer isn't a project dependency:
//   npm i --prefix /some/other/folder @resvg/resvg-js && RESVG=/some/other/folder node scripts/icons.mjs
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';

const { Resvg } = createRequire(path.join(process.env.RESVG ?? '.', 'x.js'))('@resvg/resvg-js');
const SRC = 'web/icons-src';
const OUT = 'web/public/icons';
/** The same blue as --accent-fill. */
const BLU = '#0a64f0';

const busta = (carta, segno) =>
  `<rect x="96" y="144" width="320" height="228" rx="36" fill="${carta}"/>` +
  `<path d="M112 178 L256 290 L400 178" fill="none" stroke="${segno}" stroke-width="24" stroke-linecap="round" stroke-linejoin="round"/>` +
  `<circle cx="256" cy="286" r="52" fill="${segno}"/>` +
  `<path d="M256 260 a17 17 0 0 1 9 31.400 l7 25 h-32 l7 -25 a17 17 0 0 1 9 -31.400 z" fill="${carta}"/>`;
const svg = (dentro) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><title>Posta</title>${dentro}</svg>\n`;

const varianti = {
  // Rounded corners: favicon and normal icons.
  'icon.svg': svg(`<rect x="16" y="16" width="480" height="480" rx="112" fill="${BLU}"/>${busta('#ffffff', BLU)}`),
  // Up to the edges, without transparency: for phones that crop on their own.
  'full-bleed.svg': svg(`<rect width="512" height="512" fill="${BLU}"/><g transform="translate(256 256) scale(0.86) translate(-256 -258)">${busta('#ffffff', BLU)}</g>`),
  // Notifications on Android: only transparency counts, so a white silhouette with the mark cut out.
  'badge.svg': svg(
    `<mask id="m"><rect width="512" height="512" fill="#000"/><g transform="translate(256 256) scale(1.4) translate(-256 -258)">${busta('#ffffff', '#000000')}</g></mask><rect width="512" height="512" fill="#ffffff" mask="url(#m)"/>`,
  ),
};
for (const [nome, testo] of Object.entries(varianti)) fs.writeFileSync(`${SRC}/${nome}`, testo);
fs.writeFileSync('web/public/favicon.svg', varianti['icon.svg']);

for (const [da, a, lato] of [
  ['icon.svg', 'icon-192.png', 192],
  ['icon.svg', 'icon-512.png', 512],
  ['full-bleed.svg', 'icon-maskable-512.png', 512],
  ['full-bleed.svg', 'apple-touch-icon.png', 180],
  ['badge.svg', 'badge-96.png', 96],
]) {
  fs.writeFileSync(`${OUT}/${a}`, new Resvg(varianti[da], { fitTo: { mode: 'width', value: lato } }).render().asPng());
  console.log(`${OUT}/${a}`);
}
