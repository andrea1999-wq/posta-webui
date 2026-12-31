import { describe, expect, it } from 'vitest';
import { mergePages } from '../../shared/pages';
import type { ListResponse, MessageSummary } from '../../shared/types';

const m = (accountId: string, uid: number, arrived: number) =>
  ({ accountId, folder: 'INBOX', uid, uidValidity: '1', arrived }) as MessageSummary;
const page = (messages: MessageSummary[], pending: string[] = []): ListResponse => ({
  messages,
  related: [],
  cursor: null,
  errors: [],
  reset: false,
  pending,
});
const ids = (l: MessageSummary[]) => l.map((x) => x.accountId + x.uid);

describe('pages of a merged list', () => {
  it('follow each other as they are when every mailbox answered', () => {
    expect(ids(mergePages([page([m('a', 9, 90), m('b', 5, 95)]), page([m('a', 8, 80)])]))).toEqual(['a9', 'b5', 'a8']);
    expect(mergePages([])).toEqual([]);
  });
  it('put late mailboxes where they belong, keeping the order of each mailbox', () => {
    const late = [
      page([m('a', 9, 90), m('a', 8, 70)], ['b']),
      page([m('b', 5, 95), m('b', 4, 60), m('b', 3, 80), m('a', 7, 50)]),
    ];
    expect(ids(mergePages(late))).toEqual(['b5', 'a9', 'a8', 'b4', 'b3', 'a7']);
  });
});
