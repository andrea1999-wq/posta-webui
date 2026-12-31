import { QueryClient } from '@tanstack/react-query';
import { existsSync, readdirSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { isSound, SOUNDS } from '../src/core/sounds';
import { forgetOldMessages } from '../src/reading/keep';

const ROOT = path.join(import.meta.dirname, '../../..');

describe('suoni della posta nuova', () => {
  it('ognuno ha il suo file, uguale per sito, PC e Android', () => {
    const files = SOUNDS.map(([k]) => k)
      .filter((k) => k !== 'none')
      .sort();
    expect(files).toHaveLength(6);
    const inside = (d: string) =>
      readdirSync(path.join(ROOT, d))
        .filter((f) => f.endsWith('.wav'))
        .map((f) => f.replace(/^sound_|\.wav$/g, ''))
        .sort();
    expect(inside('webui/web/public/sounds')).toEqual(files);
    for (const d of ['app/sounds', 'android/res/raw'])
      if (existsSync(path.join(ROOT, d))) expect(inside(d)).toEqual(files);
  });
  it('un nome sconosciuto non è un suono', () => {
    expect([isSound('bell'), isSound('../x'), isSound(undefined)]).toEqual([true, false, false]);
  });
});

it('in memoria restano solo gli ultimi messaggi letti', () => {
  const qc = new QueryClient();
  for (let i = 0; i < 12; i++) qc.setQueryData(['message', `m${i}`, 'auto'], { i }, { updatedAt: 1000 + i });
  qc.setQueryData(['me'], {});
  forgetOldMessages(qc, 5);
  expect(
    qc
      .getQueryCache()
      .findAll({ queryKey: ['message'] })
      .map((q) => q.queryKey[1])
      .sort(),
  ).toEqual(['m10', 'm11', 'm7', 'm8', 'm9']);
  expect(qc.getQueryData(['me'])).toEqual({});
  qc.clear();
});
