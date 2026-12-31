import type http from 'node:http';
import net, { type AddressInfo } from 'node:net';

type Greenmail = { host: string; imapPort: number; smtpPort: number };
/** What the fake mail servers accept and what they saw. */
export interface Fake {
  signIns: { where: string; user: string; token: string }[];
  neighbours: net.Server[];
  good: string;
  smtpDown: boolean;
}
export const fake = (): Fake => ({ signIns: [], neighbours: [], good: 'gettone-1', smtpDown: false });

export const listen = (s: net.Server | http.Server) =>
  new Promise<number>((ok) => s.listen(0, '127.0.0.1', () => ok((s.address() as AddressInfo).port)));
const readX = (b64: string) => /^user=(.*?)\x01auth=Bearer (.*?)\x01\x01$/.exec(Buffer.from(b64, 'base64').toString())!;

/** In front of GreenMail: understands XOAUTH2 and passes everything else along. */
export function fakeImap(gm: Greenmail, f: Fake) {
  const s = net.createServer((c) => {
    const d = net.connect(gm.imapPort, gm.host);
    let tag = '';
    let inside = false;
    d.pipe(c);
    for (const x of [c, d]) x.on('error', () => {}).on('close', () => (c.destroy(), d.destroy()));
    c.on('data', (b) => {
      const r = b.toString('latin1');
      const m = /^(\S+) AUTHENTICATE XOAUTH2\r\n$/.exec(r);
      if (inside) return void d.write(b);
      if (m) return void ((tag = m[1]!), c.write('+ \r\n'));
      if (tag && r === '\r\n') return void (c.write(`${tag} NO Invalid credentials\r\n`), (tag = ''));
      if (tag) {
        const [, user, token] = readX(r.trim())!;
        f.signIns.push({ where: 'imap', user: user!, token: token! });
        if (token !== f.good) return void c.write(`+ ${Buffer.from('{"status":"400"}').toString('base64')}\r\n`);
        inside = true;
        return void d.write(`${tag} LOGIN "${user}" "x"\r\n`);
      }
      if (/ LOGIN /.test(r)) return void c.write(`${r.split(' ')[0]} NO niente password\r\n`);
      d.write(b);
    });
  });
  f.neighbours.push(s);
  return listen(s);
}
export function fakeSmtp(gm: Greenmail, f: Fake) {
  const s = net.createServer((c) => {
    const d = net.connect(gm.smtpPort, gm.host);
    d.on('data', (b) =>
      c.write(
        b
          .toString('latin1')
          .replace(/^250[ -](.*)\r\n/, (r) =>
            /^250[ -]\S*\s?hello|localhost|127/i.test(r) ? `250-finto\r\n250 AUTH XOAUTH2\r\n` : r,
          ),
        'latin1',
      ),
    );
    for (const x of [c, d]) x.on('error', () => {}).on('close', () => (c.destroy(), d.destroy()));
    c.on('data', (b) => {
      const m = /^AUTH XOAUTH2 (\S+)\r\n$/.exec(b.toString('latin1'));
      if (!m) return void d.write(b);
      const [, user, token] = readX(m[1]!)!;
      f.signIns.push({ where: 'smtp', user: user!, token: token! });
      c.write(
        f.smtpDown
          ? '535 5.7.139 Authentication unsuccessful, SmtpClientAuthentication is disabled for the Tenant.\r\n'
          : token === f.good
            ? '235 ok\r\n'
            : '535 no\r\n',
      );
    });
  });
  f.neighbours.push(s);
  return listen(s);
}
