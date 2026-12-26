import type { ConversationRow } from '../../shared/threads';
import type { Category } from '../../shared/types';
import { tr } from './lingua';

/** Posta smart: i messaggi nuovi divisi in schede, quelli già letti sotto. Funzioni pure, senza DOM. */

export type SectionId = Category | 'seen';

export interface Section {
  id: SectionId;
  rows: ConversationRow[];
}

export const CATEGORIES: Category[] = ['person', 'notification', 'newsletter'];
export const CATEGORY_LABEL: Record<Category, string> = { person: tr`Persone`, notification: tr`Notifiche`, newsletter: tr`Newsletter` };
export const sectionTitle = (id: SectionId) => (id === 'seen' ? tr`Già letti` : CATEGORY_LABEL[id]);

/** Una conversazione a cui hai risposto è di persone, chiunque scriva. */
export function rowCategory(row: ConversationRow): Category {
  return row.thread.some((m) => m.folder !== row.folder) ? 'person' : (row.category ?? 'person');
}

/**
 * Divide le righe in schede. `keep` dice quali righe già lette restano al loro posto (quelle aperte
 * da questa vista), così l'elenco non salta mentre si legge.
 */
export function smartSections(rows: ConversationRow[], keep: (row: ConversationRow) => boolean): Section[] {
  const by = new Map<SectionId, ConversationRow[]>();
  for (const row of rows) {
    const id: SectionId = !row.seen || keep(row) ? rowCategory(row) : 'seen';
    by.set(id, [...(by.get(id) ?? []), row]);
  }
  return ([...CATEGORIES, 'seen'] as SectionId[]).flatMap((id) => (by.has(id) ? [{ id, rows: by.get(id)! }] : []));
}
