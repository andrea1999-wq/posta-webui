//! Connections to the mail servers, kept open and lent out.
use super::*;

pub(super) struct Segnando<'a>(&'a Mutex<HashMap<String, usize>>, String);
impl Drop for Segnando<'_> {
    fn drop(&mut self) { let mut m = blocca(self.0); if let Some(n) = m.get_mut(&self.1) { *n -= 1; if *n == 0 { m.remove(&self.1); } } }
}
pub(super) fn linea_elenco(casella: &str) -> String { format!("{casella}\0elenco") }
pub(super) fn criterio_stella(i: &Imap, cartella: &str) -> &'static str { if cartella != "INBOX" && gmail_tutti(cartella) && i.sa("X-GM-EXT-1") { "FLAGGED X-GM-RAW \"-in:inbox -in:drafts\" " } else { "FLAGGED " } }
pub(super) fn gmail_tutti(cartella: &str) -> bool { cartella.starts_with("[Gmail]/") || cartella.starts_with("[Google Mail]/") }
/// Lists and messages prepared ahead, and marking everything as read: long jobs nobody must queue behind.
pub(super) fn linea_fondo(casella: &str) -> String { format!("{casella}\0fondo") }
/// Marking everything as read.
pub(super) fn linea_letti(casella: &str) -> String { format!("{casella}\0letti") }
/// "mailbox.rs:123", for the log.
pub(super) fn dove(l: &Location<'_>) -> String { format!("{}:{}", l.file().rsplit('/').next().unwrap_or(""), l.line()) }
pub(super) fn linea_per(casella: &str, fondo: bool) -> String { if fondo { linea_fondo(casella) } else { linea_elenco(casella) } }
/// Jobs that can wait: rest of the conversations and folder counts.
pub(super) fn linea_fili(casella: &str) -> String { format!("{casella}\0fili") }

impl<'a> Segnando<'a> {
    pub(super) fn nuovo(m: &'a Mutex<HashMap<String, usize>>, casella: &str) -> Self { *blocca(m).entry(casella.into()).or_default() += 1; Segnando(m, casella.into()) }
}

impl Posta {
    pub(super) fn linea(&self, casella: &str) -> Arc<Linea> { blocca(&self.linee).entry(casella.into()).or_default().clone() }

    /// The mailbox connection, after verifying it belongs to the user.
    #[track_caller]
    pub fn presa<'a>(&'a self, utente: &'a str, casella: &'a str) -> impl Future<Output = Esito<Presa>> + Send + 'a { self.presa_su(utente, casella, casella) }
    /// `linea` tells apart connections of the same mailbox: the reader's and the conversations'.
    #[track_caller]
    pub fn presa_su<'a>(&'a self, utente: &'a str, casella: &'a str, linea: &'a str) -> impl Future<Output = Esito<Presa>> + Send + 'a { self.presa_per(utente, casella, linea, Location::caller()) }
    pub(super) async fn presa_per(&self, utente: &str, casella: &str, linea: &str, chi: &'static Location<'static>) -> Esito<Presa> {
        self.db.possiede(utente, casella)?;
        let (l, ora) = (self.linea(linea), Instant::now());
        let davanti = blocca(&l.tiene).map(|x| dove(x.0)).unwrap_or_default();
        let mut g = timeout(Duration::from_secs(60), l.imap.clone().lock_owned()).await.map_err(|_| {
            tracing::warn!(casella, chi = %dove(chi), davanti, adesso = blocca(&l.tiene).map(|x| dove(x.0)).unwrap_or_default(), "casella occupata: rinuncio dopo 60 secondi");
            Errore::Tempo(tr!("La casella è occupata, riprova tra poco."))
        })?;
        let coda = ora.elapsed();
        // Idle for a while: it may have dropped silently.
        if let Some((i, t)) = g.as_mut() && t.elapsed() > Duration::from_secs(20) && !matches!(timeout(Duration::from_secs(4), i.noop()).await, Ok(Ok(()))) { *g = None }
        if g.is_none() {
            let a = self.db.casella(utente, casella)?;
            *g = Some((Imap::collega(&a.imap, self.interni).await?, Instant::now()));
        }
        if ora.elapsed() > LENTA { tracing::info!(casella, chi = %dove(chi), davanti, ms_coda = coda.as_millis() as u64, ms_collegamento = (ora.elapsed() - coda).as_millis() as u64, "collegamento lento") }
        *blocca(&l.tiene) = Some((chi, Instant::now()));
        Ok(Presa { g, linea: l, casella: casella.into() })
    }
    /// Mailbox changed or deleted: away with the connection and everything remembered about it.
    pub fn dimentica(&self, casella: &str) {
        { let mut l = blocca(&self.linee); l.remove(casella); l.remove(&linea_fili(casella)); l.remove(&linea_elenco(casella)); l.remove(&linea_fondo(casella)); l.remove(&linea_letti(casella)); l.remove(&crate::subscriptions::linea(casella)); }
        self.iscrizioni.dimentica(casella);
        self.scorda_salvati(casella);
        blocca(&self.noti).retain(|k, _| k.0 != casella);
        blocca(&self.date).retain(|k, _| k.0 != casella);
        blocca(&self.riposo).remove(casella);
        self.scorda_pronti(casella);
        blocca(&self.scorta).togli(|k| k.0 == casella);
        blocca(&self.ricordi).voci.retain(|k, _| k.0 != casella);
        blocca(&self.viste).retain(|k, _| k.0 != casella);
        blocca(&self.indice).retain(|k, _| k.0 != casella);
    }
    /// The inbox, open on the connection of jobs that can wait.
    pub async fn arrivo_con_calma(&self, utente: &str, casella: &str) -> Esito<Presa> {
        let mut i = self.presa_su(utente, casella, &linea_fili(casella)).await?;
        i.riapri("INBOX").await?;
        Ok(i)
    }
    /// For the log: connections open and in use.
    pub fn collegamenti(&self) -> (usize, usize) {
        let l = blocca(&self.linee);
        l.values().fold((0, 0), |(a, u), l| match l.imap.try_lock() { Ok(g) => (a + g.is_some() as usize, u), Err(_) => (a + 1, u + 1) })
    }
    /// Who wrote what is on the lists kept ready, newest list first: their pictures are looked up before anyone sees them.
    pub fn mittenti(&self, utente: &str) -> Vec<String> {
        let mut visti = HashSet::new();
        self.in_arrivo(utente).into_iter().filter_map(|m| m.from.into_iter().next()).map(|a| a.address.trim().to_lowercase()).filter(|a| visti.insert(a.clone())).collect()
    }
    pub async fn chiudi_ferme(&self, ferma: Duration) {
        let l: Vec<_> = blocca(&self.linee).values().cloned().collect();
        for l in l {
            if let Ok(mut g) = l.imap.try_lock() && g.as_ref().is_some_and(|x| x.1.elapsed() >= ferma) && let Some((i, _)) = g.take() { i.esci().await }
        }
    }
}
