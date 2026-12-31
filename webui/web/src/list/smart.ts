import type { ConversationRow } from '../../../shared/threads';
import type { Category } from '../../../shared/types';
import { tr } from '../core/language';

/** Smart mail: new messages divided into cards, read ones below. Pure functions, no DOM. */

export type SectionId = Category | 'seen';

export interface Section {
  id: SectionId;
  rows: ConversationRow[];
}

export const CATEGORIES: Category[] = ['person', 'notification', 'newsletter'];
export const CATEGORY_LABEL: Record<Category, string> = {
  person: tr`Persone`,
  notification: tr`Notifiche`,
  newsletter: tr`Newsletter`,
};
export const sectionTitle = (id: SectionId) => (id === 'seen' ? tr`Già letti` : CATEGORY_LABEL[id]);

/** A conversation you replied to is from people, whoever writes. */
export function rowCategory(row: ConversationRow): Category {
  return row.thread.some((m) => m.folder !== row.folder) ? 'person' : (row.category ?? 'person');
}

/**
 * Divides the rows into cards. `keep` tells which already read rows stay in place (those opened
 * from this view), so the list doesn't jump while reading.
 */
export function smartSections(rows: ConversationRow[], keep: (row: ConversationRow) => boolean): Section[] {
  const by = new Map<SectionId, ConversationRow[]>();
  for (const row of rows) {
    const id: SectionId = !row.seen || keep(row) ? rowCategory(row) : 'seen';
    by.set(id, [...(by.get(id) ?? []), row]);
  }
  return ([...CATEGORIES, 'seen'] as SectionId[]).flatMap((id) => (by.has(id) ? [{ id, rows: by.get(id)! }] : []));
}
