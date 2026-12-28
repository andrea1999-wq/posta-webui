//! Italian certified mail (PEC): what the provider says the envelope is. Only what is written in the headers: anyone can write
//! them, and the provider's signature isn't verified.
use super::grezzo;
use crate::types::Indirizzo;
use mail_parser::Message;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Pec {
    /// The real message is in `postacert.eml`.
    Message,
    /// Ordinary mail that reached a certified mailbox: what is inside isn't certified.
    Anomaly,
    Receipt { receipt: String },
}
const RICEVUTE: [&str; 7] = ["accettazione", "non-accettazione", "presa-in-carico", "avvenuta-consegna", "errore-consegna", "preavviso-errore-consegna", "rilevazione-virus"];
/// Those we know write envelopes from `posta-certificata@`.
const GESTORI: [&str; 6] = ["aruba.it", "legalmail.it", "postecert.it", "actalis.it", "sicurezzapostale.it", "telecompost.it"];

pub(super) fn pec(m: &Message) -> Option<Pec> {
    if let Some(r) = grezzo(m, "X-Ricevuta").map(|r| r.to_lowercase()).filter(|r| RICEVUTE.contains(&r.as_str())) { return Some(Pec::Receipt { receipt: r }) }
    match grezzo(m, "X-Trasporto")?.to_lowercase().as_str() { "posta-certificata" => Some(Pec::Message), "errore" => Some(Pec::Anomaly), _ => None }
}
/// For whom a known provider writes an envelope: "Per conto di: anna@pec.example.com" <posta-certificata@pec.aruba.it>.
/// Two different addresses there are how it works, not a trick.
pub fn per_conto_di(da: &Indirizzo) -> Option<&str> {
    let (chi, dominio) = da.address.split_once('@')?;
    let noto = GESTORI.iter().any(|g| dominio.eq_ignore_ascii_case(g) || dominio.to_lowercase().ends_with(&format!(".{g}")));
    let nome = da.name.trim();
    let inizio = "per conto di:";
    (noto && chi.eq_ignore_ascii_case("posta-certificata") && nome.get(..inizio.len())?.eq_ignore_ascii_case(inizio)).then(|| nome[inizio.len()..].trim())
}
