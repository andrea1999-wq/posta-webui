// Installer per Windows creato e firmato su Linux: Posta.exe → firma → NSIS → firma.
// Prima: `. ambiente-app.sh` (compilatore). La firma è fatta in casa: Windows avvisa comunque alla prima apertura.
import { execFileSync } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { canale, STRUMENTI } from './canale.mjs'
const A = resolve(import.meta.dirname, '../app'), U = resolve(A, '../uscita'), F = join(A, 'firma'), T = 'x86_64-pc-windows-gnullvm'
const JSIGN = process.env.POSTA_JSIGN ?? join(STRUMENTI, 'jsign.jar'), JDK = process.env.POSTA_JDK ?? join(STRUMENTI, 'android/jdk')
const run = (c, a, o = {}) => execFileSync(c, a, { stdio: 'inherit', cwd: A, ...o })
const versione = readFileSync(join(A, 'Cargo.toml'), 'utf8').match(/^version = "([\d.]+)"/m)[1]
run('cargo', ['build', '--release', '--locked', '-j2', '--target', T], { env: { ...process.env, ...canale() } })
const reg = join(process.env.CARGO_HOME ?? join(homedir(), '.cargo'), 'registry/src'), wv = readFileSync(join(A, 'Cargo.lock'), 'utf8').match(/name = "webview2-com-sys"\nversion = "([^"]+)"/)[1]
const loader = readdirSync(reg).map(d => join(reg, d, `webview2-com-sys-${wv}/x64/WebView2Loader.dll`)).find(existsSync)
if (!loader) throw new Error('Manca WebView2Loader.dll')
const ks = join(F, 'posta-windows.p12'), pw = join(F, 'password.txt')
if (!existsSync(ks)) {
  mkdirSync(F, { recursive: true, mode: 0o700 }); writeFileSync(pw, randomBytes(24).toString('hex'), { mode: 0o600 })
  run(join(JDK, 'bin/keytool'), ['-genkeypair', '-keystore', ks, '-storetype', 'PKCS12', '-storepass:file', pw, '-alias', 'posta', '-keyalg', 'RSA', '-keysize', '4096', '-sigalg', 'SHA384withRSA', '-validity', '3650', '-dname', 'CN=Posta', '-ext', 'bc:c=ca:false', '-ext', 'ku:c=digitalSignature', '-ext', 'eku:c=codeSigning']); chmodSync(ks, 0o600)
}
const O = mkdtempSync(join(tmpdir(), 'posta-win-'))
try {
  const firma = join(O, 'firma.sh'), q = s => `'${s.replaceAll("'", "'\\''")}'`
  writeFileSync(firma, `#!/bin/sh\nexec ${q(join(JDK, 'bin/java'))} -jar ${q(JSIGN)} --keystore ${q(ks)} --storetype PKCS12 --storepass ${q('file:' + pw)} --alias posta --alg SHA-256 --name Posta --quiet "$1"\n`, { mode: 0o700 })
  const exe = join(O, 'Posta.exe'), setup = join(U, `Posta-${versione}-installa.exe`)
  copyFileSync(join(process.env.CARGO_TARGET_DIR ?? join(A, 'target'), T, 'release/Posta.exe'), exe); run(firma, [exe])
  mkdirSync(U, { recursive: true })
  run('makensis', ['-V2', '-WX', `-DVERSIONE=${versione}`, `-DUSCITA=${setup}`, `-DPROGRAMMA=${exe}`, `-DLOADER=${loader}`, `-DFIRMA=${firma}`, 'installer.nsi']); run(firma, [setup])
  console.log(setup)
} finally { rmSync(O, { recursive: true, force: true }) }
