import { spawn } from 'node:child_process';
import net from 'node:net';
import type { TestProject } from 'vitest/node';

/** Avvia un server di posta finto (GreenMail) pulito e lo ferma alla fine. Servono JAVA e GREENMAIL_JAR. */
declare module 'vitest' {
  export interface ProvidedContext {
    greenmail: { host: string; imapPort: number; smtpPort: number; imapsPort: number };
  }
}
export default async function (project: TestProject) {
  const base = 21000 + Math.floor(Math.random() * 20000);
  const [smtpPort, imapPort] = [base, base + 1];
  const p = spawn(process.env.JAVA!, [
    `-Dgreenmail.smtp.port=${smtpPort}`, `-Dgreenmail.imap.port=${imapPort}`, `-Dgreenmail.imaps.port=${base + 2}`, '-Dgreenmail.imaps.hostname=127.0.0.1', '-Dgreenmail.smtp.hostname=127.0.0.1', '-Dgreenmail.imap.hostname=127.0.0.1', '-Dgreenmail.auth.disabled', '-jar', process.env.GREENMAIL_JAR!,
  ], { stdio: 'ignore' });
  for (let i = 0; ; i++) {
    const pronto = await new Promise<boolean>((ok) => {
      const s = net.connect(imapPort, '127.0.0.1');
      s.once('data', () => (s.destroy(), ok(true)));
      s.once('error', () => ok(false));
    });
    if (pronto) break;
    if (i > 120) throw new Error('GreenMail non parte');
    await new Promise((r) => setTimeout(r, 500));
  }
  project.provide('greenmail', { host: '127.0.0.1', imapPort, smtpPort, imapsPort: base + 2 });
  return () => void p.kill('SIGKILL');
}
