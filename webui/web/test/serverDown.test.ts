import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { api, ApiError } from '../src/core/api';
import { ServerDown } from '../src/core/components/ServerDown';

const replies = (state: number, body: string) =>
  vi.stubGlobal('fetch', async () => new Response(body, { status: state, statusText: 'Bad Gateway' }));
const error = () =>
  api.me().then(
    () => null,
    (e: unknown) => e as ApiError,
  );

describe('server che non risponde', () => {
  afterEach(() => vi.unstubAllGlobals());
  it('la pagina lo dice e propone di riprovare', () => {
    const h = renderToStaticMarkup(createElement(ServerDown, { retry: () => {} }));
    expect(h).toContain('Il server non risponde');
    expect(h).toContain('Riprova</button>');
  });
  it('la pagina di errore del proxy diventa una frase chiara', async () => {
    replies(502, '<html>502 Bad Gateway</html>');
    expect(await error()).toMatchObject({ status: 502, message: 'Il server non risponde. Riprova fra poco.' });
  });
  it('un 502 spiegato dal nostro server resta com’è', async () => {
    replies(502, '{"error":"La casella non risponde"}');
    expect(await error()).toMatchObject({ status: 502, message: 'La casella non risponde' });
  });
});
