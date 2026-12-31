import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { ToastView } from '../src/core/components/ToastView';

const run = () => {};
const view = (t: object) =>
  renderToStaticMarkup(
    createElement(ToastView, { toast: { id: 1, text: 'Fatto', error: false, ...t }, onDismiss: run }),
  );

describe('avvisi in basso', () => {
  it('mentre il messaggio aspetta si può farlo partire subito o fermarlo', () => {
    const html = view({
      text: '',
      leavesAt: Date.now() + 14_500,
      also: { label: 'Invia ora', run },
      action: { label: 'Annulla', run },
    });
    expect(html).toContain('Parte fra 15 secondi');
    expect(view({ leavesAt: Date.now() + 14_500, text: 'con 2 allegati (4.2 MB)' })).toMatch(
      /15 secondi.* · con 2 allegati \(4\.2 MB\)/,
    );
    expect([...html.matchAll(/<button>(.*?)<\/button>/g)].map((m) => m[1])).toEqual(['Invia ora', 'Annulla']);
  });
  it('gli altri avvisi restano con un pulsante o nessuno', () => {
    expect(view({})).not.toContain('<button');
    expect(view({ action: { label: 'Annulla', run } }).match(/<button/g)).toHaveLength(1);
  });
});
