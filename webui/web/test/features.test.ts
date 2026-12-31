import { describe, expect, it } from 'vitest';
import type { AccountView, MessageDetail } from '../../shared/types';
import { describeRule } from '../src/settings/components/AssistantSettings';
import { blankComposer, composerFor } from '../src/writing/replies';
import { towardsOutbox } from '../src/core/routing';

describe('firma nei messaggi', () => {
  const me = { id: 'a', email: 'a@example.com' } as AccountView;
  const block = '<div class="posta-firma">Anna</div>';
  it('sta sotto il testo, e nelle risposte sopra ciò che si cita', () => {
    expect(blankComposer(me, block).html).toBe(`<p><br></p>${block}`);
    const d = {
      accountId: 'a',
      from: [],
      to: [],
      cc: [],
      bcc: [],
      replyTo: [],
      references: [],
      attachments: [],
      subject: 'x',
      date: '2026-12-26T10:00:00Z',
      html: '<div class="posta-firma">Bruno</div>',
    } as unknown as MessageDetail;
    const { html } = composerFor('reply', d, me, block);
    expect(html.indexOf('Anna')).toBeLessThan(html.indexOf('Bruno'));
    // The one quoted belongs to somebody else: it must not be taken for ours.
    expect(html.match(/posta-firma/g)).toHaveLength(1);
    expect(composerFor('editDraft', d, me).html).toContain('posta-firma');
  });
});

describe('registro degli assistenti', () => {
  it('dice in parole che cosa è successo', () => {
    const d = (tool: string, detail = '', failed = false) => describeRule({ tool, detail, failed });
    expect(d('update_messages', 'archive:3')).toBe('Ha archiviato 3 messaggi');
    expect(d('update_messages', 'trash:1')).toBe('Ha messo nel cestino un messaggio');
    expect(d('send_message', 'b@example.com')).toBe('Ha messo in uscita un messaggio per b@example.com');
    expect(d('send_message', '', true)).toBe('Ha provato a spedire un messaggio, senza riuscirci');
    expect(d('nuovo_strumento')).toBe('nuovo_strumento');
  });
  it("l'avviso apre la posta in uscita", () => {
    expect([towardsOutbox('?outbox=1'), towardsOutbox('?q=outbox'), towardsOutbox('')]).toEqual([true, false, false]);
  });
});

describe('riga che annuncia il pixel', () => {
  it('sparisce quando il messaggio si riprende o si cita', () => {
    const d = {
      accountId: 'a',
      folder: 'Drafts',
      uid: 1,
      uidValidity: '1',
      from: [],
      to: [],
      cc: [],
      bcc: [],
      replyTo: [],
      references: [],
      attachments: [],
      subject: 'x',
      date: '2026-12-26T10:00:00Z',
      html: '<p>Ciao</p><p class="posta-avviso" style="color:#777777">Questo messaggio contiene…</p>',
    } as unknown as MessageDetail;
    for (const k of ['editDraft', 'forward'] as const) {
      const { html } = composerFor(k, d, { id: 'a', email: 'a@example.com' } as AccountView);
      expect(html).toContain('<p>Ciao</p>');
      expect(html).not.toContain('contiene…');
    }
  });
});
