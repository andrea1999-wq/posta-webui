import { LOCALE, NOW, tr } from './language';
import type { Address, MessageRef, MessageSummary } from '../../../shared/types';

/** Language of dates and times. */
export const LANGUAGE = LOCALE;

export const toRef = (m: Pick<MessageSummary, 'accountId' | 'folder' | 'uid' | 'uidValidity'>): MessageRef => ({
  accountId: m.accountId,
  folder: m.folder,
  uid: m.uid,
  uidValidity: m.uidValidity,
});

export const refKey = (r: MessageRef) => `${r.accountId}|${r.folder}|${r.uidValidity}|${r.uid}`;

export function formatAddress(a: Address): string {
  if (!a.name) return a.address;
  const needsQuotes = /[",;<>@()[\]:\\]/.test(a.name);
  return `${needsQuotes ? `"${a.name.replace(/["\\]/g, '\\$&')}"` : a.name} <${a.address}>`;
}

export const displayName = (a: Address | undefined) => (a ? a.name || a.address : '');

export function formatListDate(iso: string, now = new Date()): string {
  const d = new Date(iso);
  if (d.toDateString() === now.toDateString()) return d.toLocaleTimeString(LANGUAGE, NOW);
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (d.toDateString() === yesterday.toDateString()) return tr`Ieri`;
  if (now.getTime() - d.getTime() < 6 * 86400e3 && d < now) return d.toLocaleDateString(LANGUAGE, { weekday: 'short' });
  if (d.getFullYear() === now.getFullYear()) return d.toLocaleDateString(LANGUAGE, { month: 'short', day: 'numeric' });
  return d.toLocaleDateString(LANGUAGE, { year: 'numeric', month: 'short', day: 'numeric' });
}

export const formatFullDate = (iso: string) =>
  new Date(iso).toLocaleString(LANGUAGE, { weekday: 'short', year: 'numeric', month: 'short', day: 'numeric', ...NOW });

export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  return `${Number((bytes / 1024 / 1024 / 1024).toFixed(1))} GB`;
}

export function initials(a: Address | undefined): string {
  const s = (a?.name || a?.address || '?').replace(/["']/g, '').trim();
  const parts = s.split(/[\s.@_-]+/).filter(Boolean);
  return ((parts[0]?.[0] ?? '?') + (parts.length > 1 ? (parts[1]?.[0] ?? '') : '')).toUpperCase();
}

/** Deterministic pleasant colour for an avatar. */
export function avatarColor(seed: string): string {
  let h = 0;
  for (let i = 0; i < seed.length; i++) h = (h * 31 + seed.charCodeAt(i)) % 360;
  return `hsl(${h} 55% 48%)`;
}

/** Where the server serves a sender's picture, or null for something that isn't an address. */
export function avatarUrl(email: string, version?: string): string | null {
  if (version === '') return null;
  const e = email.trim().toLowerCase();
  if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(e)) return null;
  return `/api/avatar?email=${encodeURIComponent(e)}${version ? `&v=${encodeURIComponent(version)}` : ''}`;
}

export function escapeHtml(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

export function textToHtml(text: string): string {
  return escapeHtml(text).replace(/\r?\n/g, '<br>');
}

export function prefixSubject(prefix: 'Re' | 'Fwd', subject: string): string {
  const re = prefix === 'Re' ? /^\s*(re|aw|sv|antw|r|rif)\s*:/i : /^\s*(fwd?|wg|vs|i|inoltro)\s*:/i;
  return re.test(subject) ? subject : `${prefix}: ${subject}`;
}

export const ACCOUNT_COLORS = [
  '#3b82f6',
  '#10b981',
  '#f59e0b',
  '#ef4444',
  '#8b5cf6',
  '#ec4899',
  '#14b8a6',
  '#f97316',
  '#1d4ed8',
  '#0ea5e9',
  '#06b6d4',
  '#15803d',
  '#84cc16',
  '#eab308',
  '#a16207',
  '#b91c1c',
  '#fb7185',
  '#be185d',
  '#d946ef',
  '#6d28d9',
  '#a78bfa',
  '#64748b',
  '#78716c',
  '#92400e',
];

/** Oklab: there, distances are close to what the eye sees. */
function oklab(hex: string): [number, number, number] {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}
export function colorDistance(a: string, b: string): number {
  const [x, y] = [oklab(a), oklab(b)];
  return Math.hypot(x[0] - y[0], x[1] - y[1], x[2] - y[2]);
}
/** Below this two mailboxes are hard to tell apart in the list. */
export const SIMILAR_COLORS = 0.07;

/** The colour that stands out most from those already taken. Only a suggestion: any can be chosen, even the same one. */
export function suggestColor(used: string[]): string {
  const valid = used.filter((c) => /^#[0-9a-f]{6}$/i.test(c));
  const far = (c: string) => Math.min(...valid.map((u) => colorDistance(c, u)));
  return valid.length ? ACCOUNT_COLORS.reduce((a, b) => (far(b) > far(a) ? b : a)) : ACCOUNT_COLORS[0]!;
}
