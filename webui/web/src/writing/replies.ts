import type { AccountView, Address, MessageDetail } from '../../../shared/types';
import type { ComposerInit } from './components/Composer';
import type { ReplyKind } from '../reading/components/Reader';
import type { MailtoFields } from './mailto';
import { escapeHtml, formatAddress, formatFullDate, prefixSubject, textToHtml, toRef } from '../core/util';
import { tr } from '../core/language';

const list = (addrs: Address[]) => addrs.map(formatAddress).join(', ');

function dedupe(addrs: Address[], exclude: Set<string>): Address[] {
  const seen = new Set(exclude);
  return addrs.filter((a) => {
    const k = a.address.toLowerCase();
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
}

/** In a quote the signature belongs to whoever wrote it: ours must not be put in its place. */
const quoted = (html: string) => html.replace(/ class="posta-(firma|social)"/g, '');

/** The original message body as quotable HTML (server-sanitized HTML, or escaped text). */
function originalBody(d: MessageDetail): string {
  // The line announcing the pixel applies to that send, not to a resumed draft or a quote.
  return d.html?.replace(/<p\b[^>]*\bclass="posta-avviso"[^>]*>[^<]*<\/p>/g, '') ?? textToHtml(d.text ?? '');
}

/** `signature` is the finished block, from signatures/choose.ts. */
export function blankComposer(account: AccountView, signature = ''): ComposerInit {
  return {
    accountId: account.id,
    to: '',
    cc: '',
    bcc: '',
    subject: '',
    html: `<p><br></p>${signature}`,
    inReplyTo: null,
    references: [],
    forwardFrom: null,
    forwardAttachments: [],
    replaceDraft: null,
    answering: null,
  };
}

/** A new message filled in from a mailto: link. The body is plain text. */
export function composerForMailto(fields: MailtoFields, account: AccountView, signature = ''): ComposerInit {
  return {
    ...blankComposer(account),
    to: fields.to,
    cc: fields.cc,
    bcc: fields.bcc,
    subject: fields.subject,
    html: (fields.body ? `<p>${textToHtml(fields.body)}</p>` : '<p><br></p>') + signature,
  };
}

export function composerFor(kind: ReplyKind, d: MessageDetail, account: AccountView, signature = ''): ComposerInit {
  const base = blankComposer(account);
  const ref = toRef(d);
  if (kind === 'editDraft') {
    return {
      ...base,
      to: list(d.to),
      cc: list(d.cc),
      bcc: list(d.bcc),
      subject: d.subject,
      html: originalBody(d),
      inReplyTo: d.inReplyTo,
      references: d.references,
      forwardFrom: ref,
      forwardAttachments: d.attachments.filter((a) => !a.inline),
      replaceDraft: ref,
    };
  }

  const who = d.from[0] ? escapeHtml(formatAddress(d.from[0])) : tr`qualcuno`;
  if (kind === 'forward') {
    const header = [
      `---------- ${tr`Messaggio inoltrato`} ----------`,
      tr`Da: ${list(d.from)}`,
      tr`Data: ${formatFullDate(d.date)}`,
      tr`Oggetto: ${d.subject}`,
      tr`A: ${list(d.to)}`,
      ...(d.cc.length ? [`Cc: ${list(d.cc)}`] : []),
    ]
      .map(escapeHtml)
      .join('<br>');
    return {
      ...base,
      subject: prefixSubject('Fwd', d.subject),
      html: `<p><br></p>${signature}<p>${header}</p><div>${quoted(originalBody(d))}</div>`,
      references: d.messageId ? [...d.references, d.messageId] : d.references,
      forwardFrom: ref,
      forwardAttachments: d.attachments.filter((a) => !a.inline),
    };
  }

  const self = new Set([account.email.toLowerCase()]);
  const primary = d.replyTo.length ? d.replyTo : d.from;
  let to = primary;
  let cc: Address[] = [];
  if (kind === 'replyAll') {
    // Replying to your own sent message: reply to its original recipients.
    const fromSelf = d.from.some((a) => self.has(a.address.toLowerCase()));
    to = dedupe(fromSelf ? d.to : [...primary, ...d.to], self);
    cc = dedupe(d.cc, new Set([...self, ...to.map((a) => a.address.toLowerCase())]));
  } else if (d.from.some((a) => self.has(a.address.toLowerCase()))) {
    to = d.to;
  }
  return {
    ...base,
    to: list(to),
    cc: list(cc),
    subject: prefixSubject('Re', d.subject),
    html: `<p><br></p>${signature}<p>${tr`${escapeHtml(formatFullDate(d.date))}, ${who} ha scritto:`}</p><blockquote type="cite">${quoted(originalBody(d))}</blockquote>`,
    inReplyTo: d.messageId,
    references: d.messageId ? [...d.references, d.messageId] : d.references,
    answering: ref,
  };
}

/** "Reply all" would write to more than one address, ours aside. */
export function toEveryone(d: Pick<MessageDetail, 'from' | 'to' | 'cc' | 'replyTo'>, mine: string[]): boolean {
  const own = new Set(mine.map((a) => a.toLowerCase()));
  const firsts = d.from.some((a) => own.has(a.address.toLowerCase())) ? [] : d.replyTo.length ? d.replyTo : d.from;
  return dedupe([...firsts, ...d.to, ...d.cc], own).length > 1;
}
