import { describe, expect, it } from 'vitest';
import {
  datesReversed,
  datesSwapped,
  mailboxesWith,
  including,
  withMailbox,
  withPerson,
  recentFor,
  without,
  isChoosing,
  isTyping,
  valueAt,
} from '../src/list/filters';

describe('filtri della ricerca', () => {
  it('li riconosce nelle tre lingue, con o senza spazio', () => {
    for (const q of [
      'da:anna@example.com',
      'da: anna@example.com',
      'FROM: anna@example.com',
      'fattura von:anna@example.com luce',
    ])
      expect(valueAt(q, 'da')).toBe('anna@example.com');
    for (const q of ['oggetto:"due parole"', 'subject: "due parole"', 'betreff:"due parole"'])
      expect(valueAt(q, 'oggetto')).toBe('due parole');
    for (const q of ['ha:allegato', 'has:attachment', 'hat:anhang']) expect(valueAt(q, 'allegati')).not.toBeNull();
    for (const q of ['è:nonletto', 'is:unread', 'ist:ungelesen']) expect(valueAt(q, 'nonletti')).not.toBeNull();
    expect(valueAt('è:nonletto', 'stella')).toBeNull();
    for (const q of ['Re: ciao', 'agenda:x', 'https://example.com', 'da:']) expect(valueAt(q, 'da')).toBeNull();
  });
  it('i tasti li mettono e li tolgono senza toccare il resto', () => {
    expect(including('fattura', 'da', 'it')).toBe('fattura da:');
    expect(including('fattura from:x', 'da', 'de', 'y@example.com')).toBe('fattura von:y@example.com');
    expect(including('', 'oggetto', 'en', 'due parole')).toBe('subject:"due parole"');
    expect(without('fattura is:unread luce', 'nonletti')).toBe('fattura luce');
    expect(without('oggetto: "due parole" luce', 'oggetto')).toBe('luce');
  });
  it('un filtro lasciato a metà lascia il posto al nuovo', () => {
    expect(including('fattura da:', 'da', 'it')).toBe('fattura da:');
    expect(including('fattura da: ', 'casella', 'it')).toBe('fattura casella:');
    expect(including('casella:', 'allegati', 'it')).toBe('ha:allegato');
    expect(including('da:anna', 'casella', 'en')).toBe('da:anna mailbox:');
  });
  it('la casella si sceglie fra le proprie, poi si continua a scrivere', () => {
    for (const q of ['casella:casa', 'mailbox: casa', 'fattura POSTFACH:casa luce', 'account:casa'])
      expect(valueAt(q, 'casella')).toBe('casa');
    expect([
      isChoosing('fattura casella:'),
      isChoosing('casella: la'),
      isChoosing('casella:lavoro '),
      isChoosing('fattura'),
    ]).toEqual(['', 'la', null, null]);
    expect(withMailbox('fattura casella:la', 'due@example.com')).toBe('fattura casella:due@example.com ');
    const l = [
      { name: 'Città', email: 'uno@example.com' },
      { name: 'Lavoro', email: 'due@example.com' },
    ];
    expect([mailboxesWith(l, ''), mailboxesWith(l, 'citta'), mailboxesWith(l, 'DUE@')]).toEqual([l, [l[0]], [l[1]]]);
  });
  it('dopo "da:" si suggeriscono le persone, e chi si sceglie completa il filtro', () => {
    expect(isTyping('fattura da: pep')).toEqual({ text: 'pep', person: true });
    expect(isTyping('pep')).toEqual({ text: 'pep', person: false });
    expect(withPerson('fattura to:pep', 'peppino@example.com')).toBe('fattura to:peppino@example.com');
    expect(withPerson('pep', 'peppino@example.com')).toBe('peppino@example.com');
  });
  it('si accorge delle date invertite e le scambia', () => {
    for (const q of ['dopo:2027-01-02 prima:2027-01-01', 'before:1/1/2027 luce after:2.1.27'])
      expect(datesReversed(q)).toBe(true);
    for (const q of [
      'dopo:2027-01-01 prima:2027-01-02',
      'dopo:2027-01-01 prima:2027-01-01',
      'dopo:2027-01-02',
      'dopo:x prima:y',
      '',
    ])
      expect(datesReversed(q)).toBe(false);
    const swapped = datesSwapped('luce dopo:2027-01-02 prima:2027-01-01', 'it');
    expect(swapped).toBe('luce dopo:2027-01-01 prima:2027-01-02');
    expect(datesReversed(swapped)).toBe(false);
  });
  it('fra le recenti prima quelle che iniziano così, senza badare agli accenti', () => {
    const l = ['la città', 'Citta di mare', 'treno'];
    expect(recentFor(l, 'citta', 5)).toEqual(['Citta di mare', 'la città']);
    expect(recentFor(l, '', 5)).toEqual(l);
    expect(recentFor(l, 'treno', 5)).toEqual([]);
  });
});
