import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { api, ApiError } from '../src/core/api';
import { ServerFermo } from '../src/core/components/ServerDown';

const risponde = (stato: number, corpo: string) => vi.stubGlobal('fetch', async () => new Response(corpo, { status: stato, statusText: 'Bad Gateway' }));
const errore = () => api.me().then(() => null, (e: unknown) => e as ApiError);

describe('server che non risponde', () => {
  afterEach(() => vi.unstubAllGlobals());
  it('la pagina lo dice e propone di riprovare', () => {
    const h = renderToStaticMarkup(createElement(ServerFermo, { riprova: () => {} }));
    expect(h).toContain('Il server non risponde');
    expect(h).toContain('Riprova</button>');
  });
  it('la pagina di errore del proxy diventa una frase chiara', async () => {
    risponde(502, '<html>502 Bad Gateway</html>');
    expect(await errore()).toMatchObject({ status: 502, message: 'Il server non risponde. Riprova fra poco.' });
  });
  it('un 502 spiegato dal nostro server resta com’è', async () => {
    risponde(502, '{"error":"La casella non risponde"}');
    expect(await errore()).toMatchObject({ status: 502, message: 'La casella non risponde' });
  });
});
