//! Folders where mail was imported, listed by date.
use super::*;

impl Posta {
    /// A page of a folder where mail was imported: old messages have the highest UIDs there, so the order comes
    /// from the dates. The mail server isn't asked to sort: many, Gmail among them, can't.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn per_data(&self, mut i: Presa, a: Aperta, mut p: Pagina, sorgente: &Sorgente, cursore: Option<&Posizione>, limite: usize, filtro: &Filtro) -> Esito<Pagina> {
        p.per_data = true;
        let k = (sorgente.casella.clone(), sorgente.cartella.clone());
        let mut date = blocca(&self.date).get(&k).filter(|d| d.0 == a.validita).map(|d| d.1.clone()).unwrap_or_default();
        // Only what arrived since last time. "n:*" always returns the last message, even if already known.
        let ultimo = date.iter().map(|d| d.1).max().unwrap_or(0);
        let nuovi = i.prendi(&format!("{}:*", ultimo.saturating_add(1)), "UID INTERNALDATE", true).await?;
        date.extend(nuovi.into_iter().filter(|m| m.uid > ultimo).map(|m| (m.arrivo.unwrap_or(0), m.uid)));
        if date.len() != a.esistono as usize {
            let vivi: HashSet<u32> = i.cerca(&[P::C("ALL")], true).await?.into_iter().collect();
            date.retain(|d| vivi.contains(&d.1));
        }
        date.sort_unstable();
        blocca(&self.date).insert(k, (a.validita, date.clone()));

        if !filtro.testo.is_empty() || filtro.non_letti || sorgente.stella {
            let stella = sorgente.stella.then(|| criterio_stella(&i, &sorgente.cartella));
            let trovati: HashSet<u32> = cerca_con_ripieghi(&mut i, filtro, stella.unwrap_or_default(), None).await?.into_iter().collect();
            date.retain(|d| trovati.contains(&d.1));
        }
        if let Some(c) = cursore.filter(|c| c.before_uid != u32::MAX) {
            // A bookmark from before the import has no date: the one of that message, or of the closest before it.
            let quando = c.before_arrived.or_else(|| date.iter().filter(|d| d.1 <= c.before_uid).max_by_key(|d| d.1).map(|d| d.0));
            date.retain(|d| quando.is_some_and(|q| *d < (q, c.before_uid)));
        }
        p.esaurita = date.len() <= limite;
        let mut uid: Vec<u32> = date[date.len().saturating_sub(limite)..].iter().map(|d| d.1).collect();
        if uid.is_empty() { return Ok(p) }
        uid.sort_unstable();
        p.voci = i.prendi(&compatta(&uid), "UID FLAGS INTERNALDATE", true).await?.into_iter().map(|m| Voce { s: p.s, uid: m.uid, arrivo: m.arrivo.unwrap_or(0), flag: m.flag }).collect();
        p.voci.sort_by_key(|v| std::cmp::Reverse((v.arrivo, v.uid)));
        p.voci.dedup_by_key(|v| v.uid);
        Ok(p)
    }
}
