import type { AccountFolders, AccountView, MessageSummary } from '../../../shared/types';
import type { MailboxSel } from '../core/api';
import { categoryOf, uniqueUse } from '../core/routing';
import { type Filter, without, valueAt } from '../list/filters';

export const when = (m: MessageSummary): number => Date.parse(m.date) || m.arrived;
export interface Places {
  folders: AccountFolders[];
  accounts: Pick<AccountView, 'id' | 'name' | 'email'>[];
}
const foldAccents = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
const people = (l: { name: string; address: string }[]) =>
  foldAccents(l.map((a) => `${a.name} ${a.address}`).join(' '));
/** 2026-12-01, 1/12/2026 or 1.12.26, as the server reads them (mail/query.rs). */
export function dayOf(s: string | null): number | null {
  const a = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(s ?? ''),
    b = /^(\d{1,2})[./-](\d{1,2})[./-](\d{2}|\d{4})$/.exec(s ?? '');
  const [y, m, d] = a
    ? [+a[1]!, +a[2]!, +a[3]!]
    : b
      ? [+b[3]! + (b[3]!.length === 2 ? 2000 : 0), +b[2]!, +b[1]!]
      : [0, 0, 0];
  const t = new Date(y, m - 1, d);
  return y && t.getMonth() === m - 1 && t.getDate() === d ? t.getTime() : null;
}
const FILTERS: Filter[] = ['casella', 'da', 'a', 'oggetto', 'allegati', 'nonletti', 'stella', 'dopo', 'prima'];

/** The rows of a view, newest first, and the rest of the conversations. `text`: a message's own words, for searching. */
export async function pick(
  rows: MessageSummary[],
  { folders, accounts }: Places,
  sel: MailboxSel,
  q: string,
  unread: boolean,
  text: (m: MessageSummary) => Promise<string>,
): Promise<{ here: MessageSummary[]; others: MessageSummary[] }> {
  const uses = new Map(
    folders.flatMap((a) => a.folders.map((f) => [`${a.accountId}|${f.path}`, f.specialUse] as const)),
  );
  const use = (m: MessageSummary) => uses.get(`${m.accountId}|${m.folder}`) ?? null;
  const topic = sel.accountId ? undefined : categoryOf(sel.folder);
  const every = sel.accountId ? undefined : uniqueUse(sel.folder);
  const inView = (m: MessageSummary) =>
    sel.accountId
      ? m.accountId === sel.accountId && m.folder === sel.folder
      : topic
        ? m.topic === topic
        : every === 'flagged'
          ? m.flagged
          : every
            ? use(m) === every
            : m.folder === 'INBOX';
  const f = Object.fromEntries(FILTERS.map((x) => [x, valueAt(q, x)])) as Record<Filter, string | null>;
  const words = foldAccents(FILTERS.reduce(without, q))
    .split(/\s+/)
    .map((w) => w.replace(/"/g, ''))
    .filter(Boolean);
  const after = dayOf(f.dopo),
    before = dayOf(f.prima);
  const mailboxes = f.casella
    ? new Set(
        accounts.filter((a) => foldAccents(`${a.name} ${a.email}`).includes(foldAccents(f.casella!))).map((a) => a.id),
      )
    : null;
  const matches = async (m: MessageSummary) => {
    if ((unread || f.nonletti) && m.seen) return false;
    if (mailboxes && !mailboxes.has(m.accountId)) return false;
    if (f.stella && !m.flagged) return false;
    if (f.allegati && !m.hasAttachments) return false;
    if (f.da && !people(m.from).includes(foldAccents(f.da))) return false;
    if (f.a && !people(m.to).includes(foldAccents(f.a))) return false;
    if (f.oggetto && !foldAccents(m.subject).includes(foldAccents(f.oggetto))) return false;
    if (after !== null && when(m) < after) return false;
    if (before !== null && when(m) >= before) return false;
    const near = `${foldAccents(`${m.subject} ${m.snippet}`)} ${people(m.from)} ${people(m.to)}`;
    const missing = words.filter((w) => !near.includes(w));
    if (!missing.length) return true;
    const body = foldAccents(await text(m));
    return missing.every((w) => body.includes(w));
  };
  const here: MessageSummary[] = [],
    others: MessageSummary[] = [];
  for (const m of rows) {
    if (inView(m) && (await matches(m))) here.push(m);
    else if (!['trash', 'junk', 'drafts'].includes(use(m) ?? '')) others.push(m);
  }
  here.sort((a, b) => b.arrived - a.arrived || b.uid - a.uid);
  return { here, others };
}
