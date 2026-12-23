// Compila l'APK senza Gradle: aapt2 → javac → d8 → zipalign → apksigner. In POSTA_ANDROID servono
// android.jar (platforms/android-36 dell'SDK), bt/ (build-tools 36) e jdk/ (Java 17 o più nuovo).
import { execFileSync } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { canale, STRUMENTI } from './canale.mjs'
const A = resolve(import.meta.dirname, '../android'), T = process.env.POSTA_ANDROID ?? join(STRUMENTI, 'android')
const O = mkdtempSync(join(tmpdir(), 'posta-apk-')), bt = join(T, 'bt'), jar = join(T, 'android.jar'), java = join(T, 'jdk/bin/java')
const run = (c, ...a) => execFileSync(c, a, { stdio: ['ignore', 'pipe', 'inherit'] })
const version = readFileSync(resolve(A, '../app/Cargo.toml'), 'utf8').match(/^version = "([\d.]+)"/m)[1], code = version.split('.').reduce((n, x) => n * 100 + Number(x), 0)
try {
  for (const d of ['gen', 'classi', 'dex']) mkdirSync(join(O, d))
  run(join(bt, 'aapt2'), 'compile', '--dir', join(A, 'res'), '-o', join(O, 'res.zip'))
  run(join(bt, 'aapt2'), 'link', '-o', join(O, 'base.apk'), '-I', jar, '--manifest', join(A, 'AndroidManifest.xml'), '--java', join(O, 'gen'), '--version-code', String(code), '--version-name', version, '--auto-add-overlay', join(O, 'res.zip'))
  const src = join(A, 'java/it/posta/app'), k = canale(), q = s => JSON.stringify(s ?? '')
  writeFileSync(join(O, 'gen/Canale.java'), `package it.posta.app;\nfinal class Canale { static final String BASE = ${q(k.POSTA_AGG_BASE)}, GETTONE = ${q(k.POSTA_AGG_GETTONE)}, TLS = ${q(k.POSTA_AGG_TLS)}, FIRMA = ${q(k.POSTA_AGG_SPKI)}; }\n`)
  run(join(T, 'jdk/bin/javac'), '-Xlint:-options', '-source', '11', '-target', '11', '-encoding', 'UTF-8', '-classpath', jar, '-d', join(O, 'classi'), join(O, 'gen/it/posta/app/R.java'), join(O, 'gen/Canale.java'), ...readdirSync(src).map(f => join(src, f)))
  const cls = join(O, 'classi/it/posta/app')
  run(java, '-Xmx1g', '-cp', join(bt, 'lib/d8.jar'), 'com.android.tools.r8.D8', '--release', '--min-api', '29', '--lib', jar, '--output', join(O, 'dex'), ...readdirSync(cls).map(f => join(cls, f)))
  run('python3', '-I', '-c', "import sys,zipfile; zipfile.ZipFile(sys.argv[1],'a',zipfile.ZIP_DEFLATED).write(sys.argv[2],'classes.dex')", join(O, 'base.apk'), join(O, 'dex/classes.dex'))
  run(join(bt, 'zipalign'), '-P', '16', '-f', '4', join(O, 'base.apk'), join(O, 'ok.apk'))
  // La firma va conservata: senza la stessa chiave gli aggiornamenti non si installano sopra.
  const F = join(A, 'firma'), ks = join(F, 'posta.p12'), pw = join(F, 'password.txt')
  if (!existsSync(ks)) {
    mkdirSync(F, { recursive: true, mode: 0o700 }); writeFileSync(pw, randomBytes(24).toString('hex'), { mode: 0o600 })
    run(join(T, 'jdk/bin/keytool'), '-genkeypair', '-keystore', ks, '-storetype', 'PKCS12', '-storepass:file', pw, '-alias', 'posta', '-keyalg', 'RSA', '-keysize', '4096', '-validity', '10950', '-dname', 'CN=Posta'); chmodSync(ks, 0o600)
  }
  const U = resolve(A, '../uscita'), apk = join(U, `Posta-${version}.apk`); mkdirSync(U, { recursive: true })
  run(java, '-jar', join(bt, 'lib/apksigner.jar'), 'sign', '--ks', ks, '--ks-pass', 'file:' + pw, '--ks-key-alias', 'posta', '--v4-signing-enabled', 'false', '--out', apk, join(O, 'ok.apk'))
  console.log(run(java, '-jar', join(bt, 'lib/apksigner.jar'), 'verify', '--verbose', '--min-sdk-version', '29', apk).toString().split('\n').slice(0, 5).join('\n'), '\n' + apk)
} finally { rmSync(O, { recursive: true, force: true }) }
