import type { SocialLink, SocialSet } from '../../../shared/types';
import { tr } from '../core/language';
import { escapeHtml } from '../core/util';
import { NETWORKS } from './networks';

export const SOCIAL: SocialSet = { links: [], shape: 'circle', color: '', size: 28, gap: 8 };
/** Drawn larger than it is seen, to stay sharp on every screen. */
const SHARP = 3;

const NAMES: Record<string, string> = {
  site: tr`Sito web`,
  email: tr`Email`,
  phone: tr`Telefono`,
  place: tr`Indirizzo`,
  own: tr`Altro`,
};
export const networkName = (kind: string) => NAMES[kind] ?? NETWORKS[kind]?.name ?? kind;

/** The address of a link typed as one likes: a whole address, a number, a name with or without its @. Empty if it can't be one. */
export function linkOf({ kind, to }: Pick<SocialLink, 'kind' | 'to'>): string {
  const t = to.trim();
  if (!t) return '';
  if (/^(https?:\/\/|mailto:|tel:)\S+$/i.test(t)) return t;
  const start = NETWORKS[kind]?.start ?? 'https://';
  if (kind === 'phone') return t.replace(/[^\d+]/g, '') && start + t.replace(/[^\d+]/g, '');
  if (kind === 'whatsapp' && /^[+\d][\d\s().-]*$/.test(t)) return start + t.replace(/\D/g, '').replace(/^00/, '');
  if (kind === 'email') return /^\S+@\S+$/.test(t) ? start + t : '';
  if (kind === 'place') return start + encodeURIComponent(t);
  // "www.x.it" and "instagram.com/anna" are addresses that only miss their beginning.
  if (kind === 'site' || kind === 'own' || kind === 'whatsapp' || /^[\w-]+(\.[\w-]+)+\//.test(t))
    return /^\S+\.\S+$/.test(t) ? `https://${t}` : '';
  return start + encodeURIComponent(t.replace(/^@/, ''));
}

/** White on dark colours, almost black on light ones. */
export function inkOn(color: string): string {
  const [r, g, b] = [1, 3, 5].map((n) => parseInt(color.slice(n, n + 2), 16)) as [number, number, number];
  return (r * 299 + g * 587 + b * 114) / 1000 > 165 ? '#202124' : '#ffffff';
}

/** The icon as a PNG: Gmail and Outlook don't show drawn (SVG) ones. */
export function drawIcon(kind: string, set: Pick<SocialSet, 'shape' | 'color' | 'size'>): string {
  const n = NETWORKS[kind]!;
  const side = set.size * SHARP;
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = side;
  const pen = canvas.getContext('2d')!;
  const color = set.color || n.color;
  const plain = set.shape === 'plain';
  if (!plain) {
    pen.fillStyle = color;
    pen.beginPath();
    pen.roundRect(0, 0, side, side, set.shape === 'circle' ? side / 2 : side / 5);
    pen.fill();
  }
  const scale = (side / 24) * (plain ? 0.96 : 0.56);
  pen.translate((side - 24 * scale) / 2, (side - 24 * scale) / 2);
  pen.scale(scale, scale);
  pen.fillStyle = pen.strokeStyle = plain ? color : inkOn(color);
  pen.lineWidth = 2;
  pen.lineCap = pen.lineJoin = 'round';
  const path = new Path2D(n.path);
  if (n.line) pen.stroke(path);
  else pen.fill(path);
  return canvas.toDataURL('image/png');
}

/** The row of icons, each with its link. Empty if there is none to show. `draw` is only changed by the tests. */
export function socialHtml(set: SocialSet, draw = drawIcon): string {
  const icons = set.links.flatMap((l) => {
    const href = linkOf(l);
    const src = l.kind === 'own' ? l.icon : href && draw(l.kind, set);
    if (!href || !src) return [];
    const title = escapeHtml(l.title?.trim() || networkName(l.kind));
    return `<a href="${escapeHtml(href)}" title="${title}" style="text-decoration:none"><img src="${src}" alt="${title}" width="${set.size}" height="${set.size}" style="width:${set.size}px;height:${set.size}px;border:0;vertical-align:middle;margin:0 ${set.gap}px 0 0"></a>`;
  });
  return icons.length ? `<div class="posta-social" style="margin-top:8px">${icons.join('')}</div>` : '';
}
/** In place of the icons there are, or at the end. */
export function putSocial(root: HTMLElement, html: string) {
  const old = root.querySelector('.posta-social');
  if (old) old.outerHTML = html;
  else root.insertAdjacentHTML('beforeend', html);
}
