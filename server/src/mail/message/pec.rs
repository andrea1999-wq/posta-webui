//! Italian certified mail (PEC): what the provider says the envelope is. Only what is written in the headers: anyone can write
//! them, and the provider's signature isn't verified.
use super::raw_header;
use crate::types::MailAddress;
use mail_parser::Message;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Pec {
    /// The real message is in `postacert.eml`.
    Message,
    /// Ordinary mail that reached a certified mailbox: what is inside isn't certified.
    Anomaly,
    Receipt {
        receipt: String,
    },
}
const RECEIPTS: [&str; 7] = [
    "accettazione",
    "non-accettazione",
    "presa-in-carico",
    "avvenuta-consegna",
    "errore-consegna",
    "preavviso-errore-consegna",
    "rilevazione-virus",
];
/// Those we know write envelopes from `mail-certificata@`.
const HANDLERS: [&str; 6] =
    ["aruba.it", "legalmail.it", "postecert.it", "actalis.it", "sicurezzapostale.it", "telecompost.it"];

pub(super) fn pec(m: &Message) -> Option<Pec> {
    if let Some(r) = raw_header(m, "X-Ricevuta").map(|r| r.to_lowercase()).filter(|r| RECEIPTS.contains(&r.as_str())) {
        return Some(Pec::Receipt { receipt: r });
    }
    match raw_header(m, "X-Trasporto")?.to_lowercase().as_str() {
        "posta-certificata" => Some(Pec::Message),
        "errore" => Some(Pec::Anomaly),
        _ => None,
    }
}
/// For whom a known provider writes an envelope: "Per conto di: anna@pec.example.com" <posta-certificata@pec.aruba.it>.
/// Two different addresses there are how it works, not a trick.
pub fn on_behalf_of(from: &MailAddress) -> Option<&str> {
    let (who, domain) = from.address.split_once('@')?;
    let certified =
        HANDLERS.iter().any(|g| domain.eq_ignore_ascii_case(g) || domain.to_lowercase().ends_with(&format!(".{g}")));
    let name = from.name.trim();
    let start = "per conto di:";
    (certified && who.eq_ignore_ascii_case("posta-certificata") && name.get(..start.len())?.eq_ignore_ascii_case(start))
        .then(|| name[start.len()..].trim())
}
