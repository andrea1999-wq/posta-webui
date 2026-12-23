// Pubblica una versione nuova: node scripts/pubblica.mjs 0.2.0
// Prova, compila, firma, carica su GitLab e per ultimo l'avviso: da lì server e app si aggiornano da soli.
import { execFileSync } from 'node:child_process'
import { createHash, sign } from 'node:crypto'
import { copyFileSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { canale, gettoni, SEGRETI, STRUMENTI as ST } from './canale.mjs'
const R = resolve(import.meta.dirname, '..'), v = process.argv[2]
const run = (c, a, o = {}) => execFileSync(c, a, { cwd: R, stdio: 'inherit', ...o }), git = (...a) => execFileSync('git', a, { cwd: R, encoding: 'utf8' }).trim()
const sh = (ambiente, comando) => run('bash', ['-euo', 'pipefail', '-c', `. "$1"; ${comando}`, 'x', join(ST, ambiente)])
const passo = t => console.log(`\n== ${t}`)
const numeri = s => s.split('.').map(Number), dopo = (a, b) => { const [x, y] = [numeri(a), numeri(b)]; for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] > y[i]; return false }

if (!/^\d{1,2}\.\d{1,2}\.\d{1,2}$/.test(v ?? '')) throw new Error('Uso: node scripts/pubblica.mjs 1.2.3')
const C = canale()
if (!C.POSTA_AGG_BASE) throw new Error('Mancano i segreti per pubblicare in ' + SEGRETI)
const g = gettoni(), REMOTO = g.REMOTO ?? 'origin'
if (git('status', '--porcelain')) throw new Error('Ci sono modifiche non salvate in git')
const ramo = git('branch', '--show-current')
if (git('ls-remote', '--tags', REMOTO, `refs/tags/posta-v${v}`)) throw new Error(`La ${v} è già pubblicata`)

const curl = (gettone, ...a) => execFileSync('curl', ['-qsSf', '--proto', '=https', '--cacert', join(SEGRETI, 'gitlab.crt'), '-H', '@-', ...a], { input: `Deploy-Token: ${gettone}\n`, maxBuffer: 300 << 20 })
const sha = b => createHash('sha256').update(b).digest('hex')

const file = { motore: 'motore/Cargo.toml', app: 'app/Cargo.toml', npm: 'package.json' }, attuale = readFileSync(join(R, file.app), 'utf8').match(/^version = "([\d.]+)"/m)[1]
if (attuale !== v) {
  if (!dopo(v, attuale)) throw new Error(`La ${v} non è più nuova della ${attuale}`)
  passo(`Versione ${attuale} → ${v}`)
  const metti = (f, da, a) => { const t = readFileSync(join(R, f), 'utf8'), n = t.replace(da, a); if (t === n) throw new Error('versione non trovata in ' + f); writeFileSync(join(R, f), n) }
  for (const f of [file.motore, file.app]) metti(f, /^version = "[\d.]+"/m, `version = "${v}"`)
  metti('motore/Cargo.lock', /(name = "posta"\nversion = )"[\d.]+"/, `$1"${v}"`); metti('app/Cargo.lock', /(name = "posta-app"\nversion = )"[\d.]+"/, `$1"${v}"`)
  run('npm', ['version', v, '--no-git-tag-version', '--allow-same-version'], { stdio: 'ignore' })
  run('git', ['commit', '-qam', `Versione ${v}`])
}

const T = mkdtempSync(join(tmpdir(), 'posta-pubblica-'))
try {
  passo('Prove dell\'interfaccia'); run('npx', ['vitest', 'run', '--reporter=dot'])
  passo('Prove del server'); sh('ambiente.sh', 'cd motore; cargo test --locked -q')
  passo('Pacchetto del server'); sh('ambiente.sh', 'bash installazione/pacchetto.sh')
  passo('Prove sul pacchetto vero')
  run('npx', ['vitest', 'run', '--config', 'vitest.motore.config.ts', '--reporter=dot'], { env: { ...process.env, JAVA: process.env.JAVA ?? join(ST, 'android/jdk/bin/java'), GREENMAIL_JAR: process.env.GREENMAIL_JAR ?? join(ST, 'greenmail.jar'), RADICALE: process.env.RADICALE ?? join(ST, 'radicale'), POSTA_BIN: join(R, 'dist/pacchetto/posta') } })
  passo('App Android'); run('node', ['scripts/android.mjs'])
  passo('App Windows'); sh('ambiente-app.sh', 'node scripts/windows.mjs')

  passo('Carico su GitLab')
  writeFileSync(join(R, 'dist/pacchetto/VERSIONE'), v + '\n')
  run('tar', ['-C', 'dist/pacchetto', '--owner=0', '--group=0', '-czf', join(T, 'posta-server.tgz'), 'posta', 'web', 'LICENSE', 'VERSIONE'])
  copyFileSync(join(R, `uscita/Posta-${v}.apk`), join(T, `Posta-${v}.apk`)); copyFileSync(join(R, `uscita/Posta-${v}-installa.exe`), join(T, `Posta-${v}-installa.exe`))
  if (git('status', '--porcelain')) throw new Error('La compilazione ha cambiato dei file: controlla prima di pubblicare')
  run('git', ['push', '-q', REMOTO, ramo])
  const manda = (nome, dove = `posta/${v}`) => {
    const b = readFileSync(join(T, nome)), u = `${C.POSTA_AGG_BASE}/${dove}/${nome}`
    curl(g.PUBBLICA, '-T', join(T, nome), '-o', join(T, 'risposta'), u)
    // Si rilegge con il gettone delle app: ciò che vedono loro.
    if (sha(curl(g.LEGGI, u)) !== sha(b)) throw new Error(`${nome}: caricato male`)
    console.log(`${nome} (${Math.round(statSync(join(T, nome)).size / 1024)} KB)`)
    return { file: nome, sha256: sha(b), misura: b.length }
  }
  const avviso = Buffer.from(JSON.stringify({ versione: v, data: new Date().toISOString(), server: manda('posta-server.tgz'), windows: manda(`Posta-${v}-installa.exe`), android: manda(`Posta-${v}.apk`) }))
  writeFileSync(join(T, 'ultima.txt'), Buffer.concat([Buffer.from(sign('sha256', avviso, readFileSync(join(SEGRETI, 'aggiornamenti.key'))).toString('base64') + '\n'), avviso]))
  manda('ultima.txt', 'avviso/1.0.0')
  run('git', ['tag', '-a', `posta-v${v}`, '-m', `Versione ${v}`]); run('git', ['push', '-q', REMOTO, `posta-v${v}`])
  passo(`Pubblicata la ${v}: il server si aggiorna entro un quarto d'ora, le app quando raggiungono GitLab`)
} finally { rmSync(T, { recursive: true, force: true }) }
