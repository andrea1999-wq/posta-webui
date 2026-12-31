import { describe, expect, it } from 'vitest';
import { groupConversations } from '../../shared/threads';
import type { MessageSummary } from '../../shared/types';
import { canSearchUpdates, deviceName, newest, appVersion } from '../src/core/devices';
import { smartSections } from '../src/list/smart';

const msg = (uid: number, over: Partial<MessageSummary> = {}): MessageSummary => ({
  accountId: 'a',
  folder: 'INBOX',
  uid,
  uidValidity: '1',
  messageId: `<${uid}@x>`,
  inReplyTo: null,
  references: [],
  subject: `Oggetto ${uid}`,
  from: [{ name: '', address: `m${uid}@example.com` }],
  to: [],
  date: new Date(2026, 9, 20, 12, 0, -uid).toISOString(),
  snippet: '',
  seen: false,
  flagged: false,
  answered: false,
  draft: false,
  hasAttachments: false,
  size: 1,
  category: 'person',
  ...over,
});
const ids = (rows: MessageSummary[], keep = (_: MessageSummary) => false, related: MessageSummary[] = []) =>
  smartSections(groupConversations(rows, related), keep).map((s) => [s.id, ...s.rows.map((r) => r.uid)]);

describe('posta smart', () => {
  it('mette i nuovi nelle loro schede, sempre nello stesso ordine, e i letti in fondo', () => {
    const rows = [
      msg(1, { category: 'newsletter' }),
      msg(2, { seen: true }),
      msg(3),
      msg(4, { category: 'notification' }),
      msg(5),
    ];
    expect(ids(rows)).toEqual([
      ['person', 3, 5],
      ['notification', 4],
      ['newsletter', 1],
      ['seen', 2],
    ]);
  });

  it('non mostra schede vuote e non perde messaggi', () => {
    expect(ids([msg(1, { seen: true })])).toEqual([['seen', 1]]);
    expect(ids([])).toEqual([]);
  });

  it('tiene al suo posto un messaggio aperto da qui anche dopo averlo letto', () => {
    const rows = [msg(1, { category: 'notification', seen: true }), msg(2, { seen: true })];
    expect(ids(rows, (r) => r.uid === 1)).toEqual([
      ['notification', 1],
      ['seen', 2],
    ]);
  });

  it('una conversazione a cui hai risposto sta tra le persone', () => {
    const my = msg(9, {
      folder: 'Sent',
      messageId: '<r@x>',
      inReplyTo: '<1@x>',
      references: ['<1@x>'],
      subject: 'Re: Oggetto 1',
      seen: true,
    });
    expect(ids([msg(1, { category: 'notification' })], undefined, [my])).toEqual([['person', 1]]);
  });
});

describe('nome del dispositivo', () => {
  it('riconosce browser e sistema', () => {
    expect(
      deviceName(
        'Mozilla/5.0 (Linux; Android 16) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Mobile Safari/537.36',
      ),
    ).toBe('Chrome su Android');
    expect(deviceName('Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0')).toBe(
      'Firefox su Linux',
    );
    expect(
      deviceName(
        'Mozilla/5.0 (Linux; Android 16; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/140.0 Mobile Safari/537.36 PostaApp/0.1.0',
      ),
    ).toBe('App su Android');
    expect(deviceName('curl/8')).toBe('Dispositivo sconosciuto');
  });
});

describe('versione delle app', () => {
  it('si legge dallo User-Agent e si confronta per numeri', () => {
    expect(appVersion('Mozilla/5.0 Chrome/159.0.0.0 PostaApp/0.3.10')).toBe('0.3.10');
    expect(appVersion('Mozilla/5.0 Chrome/159.0.0.0')).toBeNull();
    expect([newest('0.3.10', '0.3.9'), newest('0.3.9', '0.3.10'), newest('1.0.0', '1.0.0')]).toEqual([
      true,
      false,
      false,
    ]);
    expect([canSearchUpdates('0.3.1'), canSearchUpdates('0.3.2')]).toEqual([false, true]);
  });
});
