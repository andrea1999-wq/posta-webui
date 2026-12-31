import { describe, expect, it } from 'vitest';
import type { Signature, SignatureUse, SocialSet } from '../../shared/types';
import { blockOf, signatureBlock, signatureFor, usable, USE } from '../src/signatures/choose';
import { DETAILS, drawSignature, LAYOUTS, STYLE } from '../src/signatures/layouts';
import { NETWORKS } from '../src/signatures/networks';
import { inkOn, linkOf, SOCIAL, socialHtml } from '../src/signatures/social';

const s = (id: string, x: Partial<Signature> = {}): Signature => ({
  id,
  name: id,
  html: `<div>${id}</div>`,
  accountId: null,
  template: false,
  design: null,
  ...x,
});
const all = [s('casa'), s('breve'), s('lavoro', { accountId: 'work' }), s('modello', { template: true })];
const use = (boxes: SignatureUse['boxes']): SignatureUse => ({ ...USE, boxes });

describe('quale firma', () => {
  const u = use({
    '': { fresh: 'casa', reply: 'breve' },
    work: { fresh: 'lavoro', reply: null },
    muta: { fresh: '', reply: '' },
    persa: { fresh: 'eliminata', reply: null },
    altra: { fresh: 'lavoro', reply: null },
  });
  const id = (box: string, kind: 'fresh' | 'reply') => signatureFor(all, u, box, kind)?.id ?? null;
  it('quella della casella, poi quella di tutte', () => {
    expect(['work', 'muta', 'persa', 'altra', 'nuova'].map((b) => [id(b, 'fresh'), id(b, 'reply')])).toEqual([
      ['lavoro', 'breve'],
      [null, null],
      ['casa', 'breve'],
      ['casa', 'breve'],
      ['casa', 'breve'],
    ]);
  });
  it('nelle risposte, se non si è scelto niente, quella dei messaggi nuovi', () => {
    const v = use({ '': { fresh: 'casa', reply: null }, work: { fresh: 'lavoro', reply: null } });
    expect([signatureFor(all, v, 'work', 'reply')?.id, signatureFor(all, v, 'x', 'reply')?.id]).toEqual([
      'lavoro',
      'casa',
    ]);
  });
  it('una casella vede le sue e quelle di tutte, mai i modelli', () => {
    expect(usable(all, 'work').map((x) => x.id)).toEqual(['casa', 'breve', 'lavoro']);
    expect(usable(all, '').map((x) => x.id)).toEqual(['casa', 'breve']);
  });
  it('senza firma ne resta il posto, e la riga sopra si può togliere', () => {
    expect(signatureBlock(undefined, null, 'work', 'fresh')).toBe('<div class="posta-firma"></div>');
    expect(blockOf(all[0]!, true)).toBe('<div class="posta-firma"><div>-- </div><div>casa</div></div>');
    expect(blockOf(all[0]!, false)).toBe('<div class="posta-firma"><div>casa</div></div>');
  });
});

describe('icone dei social', () => {
  it('capisce un indirizzo comunque sia scritto', () => {
    const cases: [string, string, string][] = [
      ['instagram', '@anna.rossi', 'https://instagram.com/anna.rossi'],
      ['instagram', 'instagram.com/anna', 'https://instagram.com/anna'],
      ['x', 'https://x.com/anna', 'https://x.com/anna'],
      ['whatsapp', '+39 333 123-4567', 'https://wa.me/393331234567'],
      ['whatsapp', '0039 333 1234567', 'https://wa.me/393331234567'],
      ['whatsapp', 'wa.me/39333', 'https://wa.me/39333'],
      ['phone', '+39 011 123', 'tel:+39011123'],
      ['email', 'a@b.it', 'mailto:a@b.it'],
      ['email', 'niente', ''],
      ['site', 'www.anna.it', 'https://www.anna.it'],
      ['site', 'anna', ''],
      ['place', 'Via Roma 1, Torino', 'https://www.openstreetmap.org/search?query=Via%20Roma%201%2C%20Torino'],
      ['tiktok', ' ', ''],
      ['own', 'javascript:alert(1)', ''],
      ['site', 'javascript:alert(1).x', 'https://javascript:alert(1).x'],
    ];
    for (const [kind, to, href] of cases) expect(linkOf({ kind, to }), `${kind} ${to}`).toBe(href);
  });
  it('ogni servizio ha nome, colore e disegno', () => {
    for (const [k, n] of Object.entries(NETWORKS))
      expect([k, /^#[0-9a-fA-F]{6}$/.test(n.color), n.path.length > 20, !!n.name || !!n.line]).toEqual([
        k,
        true,
        true,
        true,
      ]);
    expect([inkOn('#000000'), inkOn('#ffee58')]).toEqual(['#ffffff', '#202124']);
  });
  it('scrive solo quelle che portano da qualche parte, senza che un nome diventi codice', () => {
    const set: SocialSet = {
      ...SOCIAL,
      size: 30,
      gap: 5,
      links: [
        { kind: 'instagram', to: 'anna', title: '"><b>' },
        { kind: 'x', to: '' },
        { kind: 'own', to: 'a.it' },
        { kind: 'own', to: 'a.it', icon: 'data:image/png;base64,BB' },
      ],
    };
    const html = socialHtml(set, () => 'data:image/png;base64,AA');
    expect(html.match(/<a /g)).toHaveLength(2);
    expect(html).toContain('width="30"');
    expect(html).not.toContain('<b>');
    expect(socialHtml(SOCIAL)).toBe('');
  });
});

describe('disposizioni', () => {
  const d = { ...DETAILS, name: 'Anna <Rossi>', role: 'Avvocata', phone: '+39 011 123', site: 'anna.it' };
  it.each(Object.keys(LAYOUTS))('%s: tutti i dati, scritti in modo innocuo', (layout) => {
    const html = drawSignature(
      d,
      { ...STYLE, layout, font: 'Trebuchet MS' },
      'data:image/png;base64,AA',
      '<i>icone</i>',
    );
    for (const x of [
      'Anna &lt;Rossi&gt;',
      'Avvocata',
      'tel:+39011123',
      'https://anna.it',
      '<i>icone</i>',
      "'Trebuchet MS'",
    ])
      expect(html).toContain(x);
    expect(html.includes('<img')).toBe(layout !== 'short');
    expect(html).not.toContain('undefined');
  });
  it('senza foto e senza dati non lascia caselle vuote', () => {
    const html = drawSignature({ ...DETAILS, name: 'Anna' }, STYLE, '', '');
    expect(html.match(/<td/g)).toHaveLength(1);
    expect(html).not.toContain('<img');
  });
});
