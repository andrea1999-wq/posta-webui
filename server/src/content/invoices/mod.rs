//! Electronic invoices as people read them. The European formats say the same things with different names: each one is
//! brought to a single shape (`Fattura`), and `vista` turns it into rows with their labels, so page and apps only draw.
//! Read: FatturaPA (also simplified) and signed .p7m, UBL (Peppol, XRechnung and the national profiles), CII (Factur-X,
//! ZUGFeRD, XRechnung, also inside a PDF), Facturae, KSeF, ebInterface, Finvoice, ISDOC, e-arve and the Hungarian NAV one.
//! The reading happens in the separate process of `sanitize.rs`: whoever sends the file can write anything in it.
//! Nothing is checked: neither the sums, nor the signature, nor whether the invoice is true.
use regex::bytes::Regex as Byte;
use roxmltree::Node;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{borrow::Cow, io::Read, sync::LazyLock};

mod envelope;
mod formats;
mod numbers;
#[cfg(test)]
mod tests;

use envelope::*;
use formats::*;
use numbers::*;

const MAX_XML: usize = 20 * 1024 * 1024;
const MAX_RIGHE: usize = 2000;
const MAX_FATTURE: usize = 50;

#[derive(Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Parte { pub nome: String, pub iva: String, pub codice: String, pub indirizzo: String, pub contatti: String }
#[derive(Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Riga { pub testo: String, pub quantita: String, pub unita: String, pub prezzo: String, pub aliquota: String, pub importo: String }
#[derive(Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Aliquota { pub percento: String, pub imponibile: String, pub imposta: String, pub nota: String }
#[derive(Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rata { pub scade: String, pub importo: String, pub modo: String, pub conto: String, pub banca: String }
#[derive(Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fattura {
    pub formato: String, pub tipo: Tipo, pub numero: String, pub data: String, pub valuta: String, pub venditore: Parte, pub cliente: Parte, pub ordine: String,
    pub note: Vec<String>, pub righe: Vec<Riga>, pub aliquote: Vec<Aliquota>, pub netto: String, pub imposta: String, pub totale: String, pub da_pagare: String,
    pub ritenuta: String, pub bollo: String, pub cassa: String, pub rate: Vec<Rata>, pub firmata: bool,
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Tipo { #[default] Fattura, Credito, Debito, Parcella, Rettifica }

// ---- which files --------------------------------------------------------------------------------

static RADICI: LazyLock<Byte> = LazyLock::new(|| Byte::new(r"FatturaElettronica|CrossIndustryInvoice|CrossIndustryDocument|ubl:schema:xsd:(?:Invoice|CreditNote)-2|facturae\.(?:es|gob\.es)|ebinterface\.at|isdoc\.cz|<Finvoice\b|nav\.gov\.hu/OSA|crd\.gov\.pl/wzor|<E_Invoice\b").unwrap());
static NEL_PDF: LazyLock<Byte> = LazyLock::new(|| Byte::new(r"(?i-u)factur-?x|zugferd|xrechnung|/Subtype\s*/text#2Fxml").unwrap());
static INCORPORATO: LazyLock<Byte> = LazyLock::new(|| Byte::new(r"(?-u)/EmbeddedFiles?\b").unwrap());

/// Whether it's worth offering to read it as an invoice. Without the content (large messages) only the name speaks.
pub fn sembra(nome: &str, tipo: &str, dati: Option<&[u8]>) -> bool {
    let n = nome.trim().to_lowercase();
    let xml = [".xml", ".xsig", ".isdoc"].iter().any(|e| n.ends_with(e)) || matches!(tipo, "text/xml" | "application/xml");
    if n.ends_with(".xml.p7m") { return true }
    match dati {
        Some(d) if d.starts_with(b"%PDF") => INCORPORATO.is_match(d) && NEL_PDF.is_match(d),
        Some(d) if xml => d.starts_with(&[0xff, 0xfe]) || d.starts_with(&[0xfe, 0xff]) || RADICI.is_match(&d[..d.len().min(64 * 1024)]),
        Some(_) => false,
        None => xml,
    }
}
/// Every invoice in the file; empty if it isn't one.
pub fn leggi(b: &[u8]) -> Vec<Fattura> {
    if b.starts_with(b"%PDF") { return dal_pdf(b).iter().map(|x| da_xml(x)).find(|l| !l.is_empty()).unwrap_or_default() }
    let l = da_xml(b);
    if !l.is_empty() { return l }
    // Also signed more than once, one envelope inside the other.
    let mut dentro = sbusta(b);
    for _ in 0..4 {
        let Some(d) = dentro else { break };
        let mut l = da_xml(&d);
        if !l.is_empty() { l.iter_mut().for_each(|f| f.firmata = true); return l }
        dentro = sbusta(&d);
    }
    vec![]
}

// ---- as it is shown -------------------------------------------------------------------------------

/// What page and apps draw: sections of rows, each with its label, its value and sometimes a second line.
pub fn vista(l: &[Fattura]) -> Value {
    let riga = |label: String, value: String| (!value.is_empty()).then(|| json!({ "label": label, "value": value }));
    let sezione = |titolo: String, righe: Vec<Value>, voci: bool| (!righe.is_empty()).then(|| if voci { json!({ "title": titolo, "rows": righe, "lines": true }) } else { json!({ "title": titolo, "rows": righe }) });
    let parte = |p: &Parte| [riga(tr!("Nome"), p.nome.clone()), riga(tr!("Partita IVA"), p.iva.clone()), riga(tr!("Codice fiscale o registro"), if p.codice == p.iva { String::new() } else { p.codice.clone() }), riga(tr!("Indirizzo"), p.indirizzo.clone()), riga(tr!("Contatti"), p.contatti.clone())].into_iter().flatten().collect::<Vec<_>>();
    let fatture: Vec<Value> = l.iter().map(|f| {
        let s = |x: &str| soldi(x, &f.valuta);
        let tipo = match f.tipo { Tipo::Fattura => tr!("Fattura"), Tipo::Credito => tr!("Nota di credito"), Tipo::Debito => tr!("Nota di debito"), Tipo::Parcella => tr!("Parcella"), Tipo::Rettifica => tr!("Fattura rettificativa") };
        let righe = f.righe.iter().map(|r| {
            let quanto = if r.quantita.is_empty() { s(&r.prezzo) } else { insieme(&[insieme(&[numero(&r.quantita, 0), unita(&r.unita)], " "), s(&r.prezzo)], " × ") };
            let note = insieme(&[quanto, if r.aliquota.is_empty() { String::new() } else { tr!("IVA {0}", percento(&r.aliquota)) }], " · ");
            json!({ "label": if r.testo.is_empty() { "–" } else { &r.testo }, "note": note, "value": s(&r.importo) })
        }).collect();
        let aliquote = f.aliquote.iter().map(|a| json!({ "label": if a.percento.is_empty() { tr!("IVA") } else { tr!("IVA {0}", percento(&a.percento)) }, "note": insieme(&[if a.imponibile.is_empty() { String::new() } else { tr!("su {0}", s(&a.imponibile)) }, a.nota.clone()], " · "), "value": s(&a.imposta) })).collect();
        let diverso = |a: &str| decimale(a) != decimale(&f.totale);
        let totali = [riga(tr!("Imponibile"), s(&f.netto)), riga(tr!("IVA"), s(&f.imposta)), riga(tr!("Cassa previdenziale"), s(&f.cassa)), riga(tr!("Bollo"), s(&f.bollo)), riga(tr!("Totale"), s(&f.totale)), riga(tr!("Ritenuta"), s(if decimale(&f.ritenuta) == Some(0) { "" } else { &f.ritenuta })), riga(tr!("Da pagare"), if diverso(&f.da_pagare) { s(&f.da_pagare) } else { String::new() })].into_iter().flatten().collect();
        let una = f.rate.len() == 1;
        let mut pagamento: Vec<Value> = vec![];
        for r in &f.rate {
            let importo = if una && decimale(&r.importo) == decimale(&f.totale) { String::new() } else { s(&r.importo) };
            let modo = match &*r.modo { "bonifico" => tr!("Bonifico"), "carta" => tr!("Carta"), "contanti" => tr!("Contanti"), "assegno" => tr!("Assegno"), "addebito" => tr!("Addebito sul conto"), "riba" => "RiBa".into(), "bollettino" => tr!("Bollettino postale"), "pagopa" => "PagoPA".into(), _ => String::new() };
            if una { pagamento.extend([riga(tr!("Scadenza"), data(&r.scade)), riga(tr!("Importo"), importo), riga(tr!("Modo"), modo)].into_iter().flatten()) }
            else { pagamento.push(json!({ "label": if r.scade.is_empty() { tr!("Rata") } else { tr!("Entro il {0}", data(&r.scade)) }, "note": modo, "value": importo })) }
        }
        let mut conti: Vec<_> = f.rate.iter().flat_map(|r| [riga(tr!("Conto (IBAN)"), r.conto.clone()), riga("BIC".into(), r.banca.clone())]).flatten().collect();
        conti.dedup();
        pagamento.extend(conti);
        let altro = [riga(tr!("Ordine o riferimento"), f.ordine.clone())].into_iter().flatten().chain(f.note.iter().map(|n| json!({ "label": tr!("Nota"), "value": n }))).collect();
        json!({
            "title": insieme(&[tipo, f.numero.clone()], " "), "date": data(&f.data), "format": f.formato, "signed": f.firmata, "total": s(if f.totale.is_empty() { &f.da_pagare } else { &f.totale }),
            "sections": ([sezione(tr!("Chi vende"), parte(&f.venditore), false), sezione(tr!("Chi compra"), parte(&f.cliente), false), sezione(tr!("Voci"), righe, true), sezione(tr!("Imposte"), aliquote, true), sezione(tr!("Totali"), totali, false), sezione(tr!("Pagamento"), pagamento, !una), sezione(tr!("Altro"), altro, false)].into_iter().flatten().collect::<Vec<_>>()),
        })
    }).collect();
    json!({ "invoices": fatture, "warning": tr!("Posta mostra che cosa c'è scritto nel file: non controlla la firma né se la fattura è vera.") })
}
