import { expect, it } from 'vitest';
import { Motore } from './engine.js';

it('foto opzionali: prima il sito, poi solo il dominio a DuckDuckGo, una volta per sito', async () => {
  const ctx = new Motore();
  try {
    await ctx.avvia();
    const cookie = await ctx.entra();
    const headers = { cookie, 'x-posta': '1', 'content-type': 'application/json' };
    const foto = (email: string) => ctx.inject({ method: 'GET', url: '/api/avatar?email=' + encodeURIComponent(email), headers });
    const prima = 'anna@notizie.example.org';
    expect((await foto(prima)).statusCode).toBe(404);
    expect(ctx.immagini).toEqual([]);
    expect((await ctx.inject({ method: 'PUT', url: '/api/preferences', headers, payload: JSON.stringify({contactPhotos: true}) })).statusCode).toBe(200);
    const r = await foto(prima);
    expect(ctx.immagini.slice(2)).toEqual(['https://example.org/favicon.ico', 'https://www.example.org/favicon.ico', 'https://icons.duckduckgo.com/ip3/example.org.ico']);
    expect(r.statusCode).toBe(200);
    expect(r.headers['content-type']).toBe('image/png');
    expect(r.rawPayload.subarray(0, 8).toString('hex')).toBe('89504e470d0a1a0a');
    expect((await foto('info@example.org')).rawPayload).toEqual(r.rawPayload);
    expect(ctx.immagini).toHaveLength(7);
    expect((await foto('demo@gmail.com')).statusCode).toBe(404);
    expect(ctx.immagini).toHaveLength(9);
  } finally { await ctx.close(); }
});
