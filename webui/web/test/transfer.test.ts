import { describe, expect, it } from 'vitest';
import type { Transfer } from '../../shared/types';
import { ApiError } from '../src/core/api';
import { transferText } from '../src/transfer/transferText';
import { sendPieces, type SendPiece } from '../src/transfer/upload';

const t = (x: Partial<Transfer>): Transfer => ({
  id: 'a',
  kind: 'import',
  accountId: 'c',
  name: 'a.zip',
  state: 'done',
  error: null,
  done: 0,
  skipped: 0,
  failed: 0,
  folder: '',
  percent: 100,
  ...x,
});

describe('importa ed esporta', () => {
  it('dice com’è andata', () => {
    expect(transferText(t({ done: 5 }))).toBe('Importati: 5');
    expect(transferText(t({ done: 5, skipped: 2, failed: 1 }))).toBe('Importati: 5, già presenti: 2, non riusciti: 1');
    expect(transferText(t({ kind: 'export', done: 3, skipped: 4 }))).toBe('Esportati: 3');
    expect(transferText(t({ state: 'failed', error: 'Il file è rovinato' }))).toBe('Il file è rovinato');
    expect(transferText(t({ state: 'failed', error: 'Casella piena.', done: 7 }))).toBe('Casella piena. Importati: 7');
    expect(transferText(t({ state: 'cancelled', done: 1 }))).toBe('Importazione fermata. Importati: 1');
  });
  const file = new Blob(['0123456789']);
  const never = new AbortController().signal;
  it('manda il file a pezzi e riprende da dove il server è arrivato', async () => {
    const sent: string[] = [];
    let drops = true;
    const send: SendPiece = async (_, at, b) => {
      sent.push(`${at}:${await b.text()}`);
      // Arrived, but the answer got lost: sending it again, the server says how far it is.
      if (at === 4 && drops) throw ((drops = false), new TypeError('rete'));
      return at === 4 ? 8 : at + b.size;
    };
    const steps: number[] = [];
    await sendPieces('x', file, 4, never, (n) => steps.push(n), send, 1);
    expect(sent).toEqual(['0:0123', '4:4567', '4:4567', '8:89']);
    expect(steps).toEqual([4, 8, 10]);
  });
  it('non insiste se il server rifiuta, e si può fermare', async () => {
    let n = 0;
    await expect(
      sendPieces(
        'x',
        file,
        4,
        never,
        () => undefined,
        async () => {
          n++;
          throw new ApiError('no', 404);
        },
        1,
      ),
    ).rejects.toThrow('no');
    expect(n).toBe(1);
    const s = new AbortController();
    await expect(
      sendPieces(
        'x',
        file,
        4,
        s.signal,
        () => s.abort(),
        async (_, at) => {
          s.signal.throwIfAborted();
          return at + 4;
        },
        1,
      ),
    ).rejects.toThrow();
  });
});
