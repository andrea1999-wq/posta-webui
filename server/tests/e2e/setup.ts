import { spawn } from 'node:child_process';
import net from 'node:net';
import type { TestProject } from 'vitest/node';

/** Starts a clean fake mail server (GreenMail) and stops it at the end. Needs JAVA and GREENMAIL_JAR. */
declare module 'vitest' {
  export interface ProvidedContext {
    greenmail: { host: string; imapPort: number; smtpPort: number; imapsPort: number };
  }
}
export default async function (project: TestProject) {
  const base = 21000 + Math.floor(Math.random() * 20000);
  const [smtpPort, imapPort] = [base, base + 1];
  const p = spawn(
    process.env.JAVA!,
    [
      `-Dgreenmail.smtp.port=${smtpPort}`,
      `-Dgreenmail.imap.port=${imapPort}`,
      `-Dgreenmail.imaps.port=${base + 2}`,
      '-Dgreenmail.imaps.hostname=127.0.0.1',
      '-Dgreenmail.smtp.hostname=127.0.0.1',
      '-Dgreenmail.imap.hostname=127.0.0.1',
      '-Dgreenmail.auth.disabled',
      '-jar',
      process.env.GREENMAIL_JAR!,
    ],
    { stdio: 'ignore' },
  );
  for (let i = 0; ; i++) {
    const ready = await new Promise<boolean>((ok) => {
      const s = net.connect(imapPort, '127.0.0.1');
      // It greets before it has finished setting itself up: it's ready only once it lets anyone in.
      // Another name each time: one refused while it was starting can stay refused.
      s.once('data', () => {
        s.once('data', (d) => (s.destroy(), ok(d.toString().startsWith('a OK'))));
        s.write(`a LOGIN ready${i}@example.com x\r\n`);
      });
      s.once('error', () => ok(false));
    });
    if (ready) break;
    if (i > 120) throw new Error('GreenMail non parte');
    await new Promise((r) => setTimeout(r, 500));
  }
  project.provide('greenmail', { host: '127.0.0.1', imapPort, smtpPort, imapsPort: base + 2 });
  return () => void p.kill('SIGKILL');
}
