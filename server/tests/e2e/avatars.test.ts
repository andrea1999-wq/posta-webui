import { expect, it } from 'vitest';
import { Engine } from './engine.js';

it('foto opzionali: prima il sito, poi solo il dominio a DuckDuckGo, una volta per sito', async () => {
  const ctx = new Engine();
  try {
    await ctx.startUp();
    const cookie = await ctx.enter();
    const headers = { cookie, 'x-posta': '1', 'content-type': 'application/json' };
    const photo = (email: string) =>
      ctx.inject({ method: 'GET', url: '/api/avatar?email=' + encodeURIComponent(email), headers });
    const before = 'anna@notizie.example.org';
    expect((await photo(before)).statusCode).toBe(404);
    expect(ctx.images).toEqual([]);
    expect(
      (
        await ctx.inject({
          method: 'PUT',
          url: '/api/preferences',
          headers,
          payload: JSON.stringify({ contactPhotos: true }),
        })
      ).statusCode,
    ).toBe(200);
    const r = await photo(before);
    expect(ctx.images.slice(2)).toEqual([
      'https://example.org/favicon.ico',
      'https://www.example.org/favicon.ico',
      'https://icons.duckduckgo.com/ip3/example.org.ico',
    ]);
    expect(r.statusCode).toBe(200);
    expect(r.headers['content-type']).toBe('image/png');
    expect(r.rawPayload.subarray(0, 8).toString('hex')).toBe('89504e470d0a1a0a');
    expect((await photo('info@example.org')).rawPayload).toEqual(r.rawPayload);
    expect(ctx.images).toHaveLength(7);
    expect((await photo('demo@gmail.com')).statusCode).toBe(404);
    expect(ctx.images).toHaveLength(9);
  } finally {
    await ctx.close();
  }
});
