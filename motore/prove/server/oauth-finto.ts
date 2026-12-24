import type http from 'node:http';
import net, { type AddressInfo } from 'node:net';

type Greenmail = { host: string; imapPort: number; smtpPort: number };
/** Che cosa accettano i server di posta finti e che cosa hanno visto. */
export interface Finto {
  accessi: { dove: string; user: string; token: string }[];
  vicini: net.Server[];
  buono: string;
  smtpSpento: boolean;
}
export const finto = (): Finto => ({ accessi: [], vicini: [], buono: 'gettone-1', smtpSpento: false });

export const ascolta = (s: net.Server | http.Server) => new Promise<number>((ok) => s.listen(0, '127.0.0.1', () => ok((s.address() as AddressInfo).port)));
const leggiX = (b64: string) => /^user=(.*?)\x01auth=Bearer (.*?)\x01\x01$/.exec(Buffer.from(b64, 'base64').toString())!;

/** Davanti a GreenMail: capisce XOAUTH2 e per il resto passa tutto. */
export function imapFinto(gm: Greenmail, f: Finto) {
  const s = net.createServer((c) => {
    const d = net.connect(gm.imapPort, gm.host);
    let tag = '';
    let dentro = false;
    d.pipe(c);
    for (const x of [c, d]) x.on('error', () => {}).on('close', () => (c.destroy(), d.destroy()));
    c.on('data', (b) => {
      const r = b.toString('latin1');
      const m = /^(\S+) AUTHENTICATE XOAUTH2\r\n$/.exec(r);
      if (dentro) return void d.write(b);
      if (m) return void ((tag = m[1]!), c.write('+ \r\n'));
      if (tag && r === '\r\n') return void (c.write(`${tag} NO Invalid credentials\r\n`), (tag = ''));
      if (tag) {
        const [, user, token] = leggiX(r.trim())!;
        f.accessi.push({ dove: 'imap', user: user!, token: token! });
        if (token !== f.buono) return void c.write(`+ ${Buffer.from('{"status":"400"}').toString('base64')}\r\n`);
        dentro = true;
        return void d.write(`${tag} LOGIN "${user}" "x"\r\n`);
      }
      if (/ LOGIN /.test(r)) return void c.write(`${r.split(' ')[0]} NO niente password\r\n`);
      d.write(b);
    });
  });
  f.vicini.push(s);
  return ascolta(s);
}
export function smtpFinto(gm: Greenmail, f: Finto) {
  const s = net.createServer((c) => {
    const d = net.connect(gm.smtpPort, gm.host);
    d.on('data', (b) => c.write(b.toString('latin1').replace(/^250[ -](.*)\r\n/, (r) => (/^250[ -]\S*\s?hello|localhost|127/i.test(r) ? `250-finto\r\n250 AUTH XOAUTH2\r\n` : r)), 'latin1'));
    for (const x of [c, d]) x.on('error', () => {}).on('close', () => (c.destroy(), d.destroy()));
    c.on('data', (b) => {
      const m = /^AUTH XOAUTH2 (\S+)\r\n$/.exec(b.toString('latin1'));
      if (!m) return void d.write(b);
      const [, user, token] = leggiX(m[1]!)!;
      f.accessi.push({ dove: 'smtp', user: user!, token: token! });
      c.write(f.smtpSpento ? '535 5.7.139 Authentication unsuccessful, SmtpClientAuthentication is disabled for the Tenant.\r\n' : token === f.buono ? '235 ok\r\n' : '535 no\r\n');
    });
  });
  f.vicini.push(s);
  return ascolta(s);
}
