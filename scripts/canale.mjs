// Facoltativo: senza segreti le app si compilano lo stesso, ma non cercano aggiornamenti. Vedi installazione/aggiorna/README.md.
// Dove le app cercano gli aggiornamenti. Indirizzo, gettone di sola lettura e chiavi stanno fuori dal repo.
import { createHash, createPublicKey, X509Certificate } from 'node:crypto'
import { existsSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
/** Compilatori, chiavi e gettoni stanno accanto al repo, mai dentro. */
export const STRUMENTI = process.env.POSTA_STRUMENTI ?? resolve(import.meta.dirname, '../../posta-strumenti')
export const SEGRETI = process.env.POSTA_SEGRETI ?? join(STRUMENTI, 'segreti')
export function gettoni() { return Object.fromEntries(readFileSync(join(SEGRETI, 'gettoni'), 'utf8').trim().split('\n').map(r => r.split(/=(.*)/s).slice(0, 2))) }
/** Vuoto se manca qualcosa: l'app compilata così non cerca aggiornamenti. */
export function canale() {
  if (!['gettoni', 'gitlab.crt', 'aggiornamenti.key'].every(f => existsSync(join(SEGRETI, f)))) return {}
  const g = gettoni()
  if (!/^https:\/\/[^/]+$/.test(g.GITLAB ?? '')) throw new Error('In gettoni manca GITLAB=https://…')
  const spki = createPublicKey(readFileSync(join(SEGRETI, 'aggiornamenti.key'))).export({ type: 'spki', format: 'der' })
  return {
    POSTA_AGG_BASE: `${g.GITLAB}/api/v4/projects/${g.PACCHETTI_ID}/packages/generic`, POSTA_AGG_GETTONE: g.LEGGI,
    POSTA_AGG_TLS: createHash('sha256').update(new X509Certificate(readFileSync(join(SEGRETI, 'gitlab.crt'))).publicKey.export({ type: 'spki', format: 'der' })).digest('base64'),
    // Il punto della curva da solo (65 byte in fondo) per l'app PC, la chiave intera per Android.
    POSTA_AGG_FIRMA: spki.subarray(-65).toString('base64'), POSTA_AGG_SPKI: spki.toString('base64'),
  }
}
