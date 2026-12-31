//! Electronic invoices as people read them. The European formats say the same things with different names: each one is
//! brought to a single shape (`Invoice`), and `view` turns it into rows with their labels, so page and apps only draw.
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
mod national;
mod numbers;
#[cfg(test)]
mod tests;

use envelope::*;
use formats::*;
use national::*;
use numbers::*;

const MAX_XML: usize = 20 * 1024 * 1024;
const MAX_ROWS: usize = 2000;
const MAX_INVOICES: usize = 50;

#[derive(Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Party {
    #[serde(rename = "nome")]
    pub name: String,
    #[serde(rename = "iva")]
    pub vat: String,
    #[serde(rename = "codice")]
    pub code: String,
    #[serde(rename = "indirizzo")]
    pub address: String,
    #[serde(rename = "contatti")]
    pub contacts: String,
}
#[derive(Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    #[serde(rename = "testo")]
    pub text: String,
    #[serde(rename = "quantita")]
    pub quantity: String,
    #[serde(rename = "unita")]
    pub unit: String,
    #[serde(rename = "prezzo")]
    pub price: String,
    #[serde(rename = "aliquota")]
    pub tax_rate: String,
    #[serde(rename = "importo")]
    pub amount: String,
}
#[derive(Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TaxRate {
    #[serde(rename = "percento")]
    pub percent: String,
    #[serde(rename = "imponibile")]
    pub taxable: String,
    #[serde(rename = "imposta")]
    pub tax: String,
    #[serde(rename = "nota")]
    pub note: String,
}
#[derive(Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Installment {
    #[serde(rename = "scade")]
    pub due_on: String,
    #[serde(rename = "importo")]
    pub amount: String,
    #[serde(rename = "modo")]
    pub mode: String,
    #[serde(rename = "conto")]
    pub bank_account: String,
    #[serde(rename = "banca")]
    pub bank: String,
}
#[derive(Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Invoice {
    #[serde(rename = "formato")]
    pub file_format: String,
    #[serde(rename = "tipo")]
    pub kind: Kind,
    #[serde(rename = "numero")]
    pub number: String,
    #[serde(rename = "data")]
    pub date: String,
    #[serde(rename = "valuta")]
    pub currency: String,
    #[serde(rename = "venditore")]
    pub vendor: Party,
    #[serde(rename = "cliente")]
    pub customer: Party,
    #[serde(rename = "ordine")]
    pub order: String,
    #[serde(rename = "note")]
    pub notes: Vec<String>,
    #[serde(rename = "righe")]
    pub lines: Vec<Line>,
    #[serde(rename = "aliquote")]
    pub tax_rates: Vec<TaxRate>,
    #[serde(rename = "netto")]
    pub net: String,
    #[serde(rename = "imposta")]
    pub tax: String,
    #[serde(rename = "totale")]
    pub total: String,
    #[serde(rename = "da_pagare")]
    pub to_pay: String,
    #[serde(rename = "ritenuta")]
    pub withholding: String,
    #[serde(rename = "bollo")]
    pub stamp_duty: String,
    #[serde(rename = "cassa")]
    pub pension_fund: String,
    #[serde(rename = "rate")]
    pub installments: Vec<Installment>,
    #[serde(rename = "firmata")]
    pub is_signed: bool,
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    #[serde(rename = "Fattura")]
    Invoice,
    #[serde(rename = "Credito")]
    Credit,
    #[serde(rename = "Debito")]
    Debit,
    #[serde(rename = "Parcella")]
    Bill,
    #[serde(rename = "Rettifica")]
    Adjustment,
}

// ---- which files --------------------------------------------------------------------------------

static ROOTS: LazyLock<Byte> = LazyLock::new(|| {
    Byte::new(r"FatturaElettronica|CrossIndustryInvoice|CrossIndustryDocument|ubl:schema:xsd:(?:Invoice|CreditNote)-2|facturae\.(?:es|gob\.es)|ebinterface\.at|isdoc\.cz|<Finvoice\b|nav\.gov\.hu/OSA|crd\.gov\.pl/wzor|<E_Invoice\b").unwrap()
});
static IN_PDF: LazyLock<Byte> =
    LazyLock::new(|| Byte::new(r"(?i-u)factur-?x|zugferd|xrechnung|/Subtype\s*/text#2Fxml").unwrap());
static EMBEDDED: LazyLock<Byte> = LazyLock::new(|| Byte::new(r"(?-u)/EmbeddedFiles?\b").unwrap());

/// Whether it's worth offering to read it as an invoice. Without the content (large messages) only the name speaks.
pub fn looks_like(name: &str, kind: &str, data: Option<&[u8]>) -> bool {
    let n = name.trim().to_lowercase();
    let xml =
        [".xml", ".xsig", ".isdoc"].iter().any(|e| n.ends_with(e)) || matches!(kind, "text/xml" | "application/xml");
    if n.ends_with(".xml.p7m") {
        return true;
    }
    match data {
        Some(d) if d.starts_with(b"%PDF") => EMBEDDED.is_match(d) && IN_PDF.is_match(d),
        Some(d) if xml => {
            d.starts_with(&[0xff, 0xfe]) || d.starts_with(&[0xfe, 0xff]) || ROOTS.is_match(&d[..d.len().min(64 * 1024)])
        }
        Some(_) => false,
        None => xml,
    }
}
/// Every invoice in the file; empty if it isn't one.
pub fn read(b: &[u8]) -> Vec<Invoice> {
    if b.starts_with(b"%PDF") {
        return from_pdf(b).iter().map(|x| from_xml(x)).find(|l| !l.is_empty()).unwrap_or_default();
    }
    let l = from_xml(b);
    if !l.is_empty() {
        return l;
    }
    // Also signed more than once, one envelope inside the other.
    let mut inside = unwrap_mail(b);
    for _ in 0..4 {
        let Some(d) = inside else { break };
        let mut l = from_xml(&d);
        if !l.is_empty() {
            l.iter_mut().for_each(|f| f.is_signed = true);
            return l;
        }
        inside = unwrap_mail(&d);
    }
    vec![]
}

// ---- as it is shown -------------------------------------------------------------------------------

/// What page and apps draw: sections of rows, each with its label, its value and sometimes a second line.
pub fn view(l: &[Invoice]) -> Value {
    let line = |label: String, value: String| (!value.is_empty()).then(|| json!({ "label": label, "value": value }));
    let section = |title: String, lines: Vec<Value>, items: bool| {
        (!lines.is_empty()).then(|| {
            if items {
                json!({ "title": title, "rows": lines, "lines": true })
            } else {
                json!({ "title": title, "rows": lines })
            }
        })
    };
    let party = |p: &Party| {
        [
            line(tr!("Nome"), p.name.clone()),
            line(tr!("Partita IVA"), p.vat.clone()),
            line(tr!("Codice fiscale o registro"), if p.code == p.vat { String::new() } else { p.code.clone() }),
            line(tr!("Indirizzo"), p.address.clone()),
            line(tr!("Contatti"), p.contacts.clone()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
    };
    let shown = |f: &Invoice| {
        let s = |x: &str| money(x, &f.currency);
        let kind = match f.kind {
            Kind::Invoice => tr!("Fattura"),
            Kind::Credit => tr!("Nota di credito"),
            Kind::Debit => tr!("Nota di debito"),
            Kind::Bill => tr!("Parcella"),
            Kind::Adjustment => tr!("Fattura rettificativa"),
        };
        let lines = f
            .lines
            .iter()
            .map(|r| {
                let how_much = if r.quantity.is_empty() {
                    s(&r.price)
                } else {
                    join(&[join(&[number(&r.quantity, 0), unit(&r.unit)], " "), s(&r.price)], " × ")
                };
                let notes = join(
                    &[
                        how_much,
                        if r.tax_rate.is_empty() { String::new() } else { tr!("IVA {0}", percent(&r.tax_rate)) },
                    ],
                    " · ",
                );
                json!({ "label": if r.text.is_empty() { "–" } else { &r.text }, "note": notes, "value": s(&r.amount) })
            })
            .collect();
        let tax_rates = f
            .tax_rates
            .iter()
            .map(|a| {
                let label = if a.percent.is_empty() { tr!("IVA") } else { tr!("IVA {0}", percent(&a.percent)) };
                let taxable = if a.taxable.is_empty() { String::new() } else { tr!("su {0}", s(&a.taxable)) };
                json!({ "label": label, "note": join(&[taxable, a.note.clone()], " · "), "value": s(&a.tax) })
            })
            .collect();
        let different = |a: &str| decimal(a) != decimal(&f.total);
        let totals = [
            line(tr!("Imponibile"), s(&f.net)),
            line(tr!("IVA"), s(&f.tax)),
            line(tr!("Cassa previdenziale"), s(&f.pension_fund)),
            line(tr!("Bollo"), s(&f.stamp_duty)),
            line(tr!("Totale"), s(&f.total)),
            line(tr!("Ritenuta"), s(if decimal(&f.withholding) == Some(0) { "" } else { &f.withholding })),
            line(tr!("Da pagare"), if different(&f.to_pay) { s(&f.to_pay) } else { String::new() }),
        ]
        .into_iter()
        .flatten()
        .collect();
        let one = f.installments.len() == 1;
        let mut payment: Vec<Value> = vec![];
        for r in &f.installments {
            let amount = if one && decimal(&r.amount) == decimal(&f.total) { String::new() } else { s(&r.amount) };
            let mode = match &*r.mode {
                "bonifico" => tr!("Bonifico"),
                "carta" => tr!("Carta"),
                "contanti" => tr!("Contanti"),
                "assegno" => tr!("Assegno"),
                "addebito" => tr!("Addebito sul conto"),
                "riba" => "RiBa".into(),
                "bollettino" => tr!("Bollettino postale"),
                "pagopa" => "PagoPA".into(),
                _ => String::new(),
            };
            if one {
                payment.extend(
                    [line(tr!("Scadenza"), date(&r.due_on)), line(tr!("Importo"), amount), line(tr!("Modo"), mode)]
                        .into_iter()
                        .flatten(),
                )
            } else {
                payment.push(json!({
                    "label": if r.due_on.is_empty() { tr!("Rata") } else { tr!("Entro il {0}", date(&r.due_on)) },
                    "note": mode,
                    "value": amount,
                }))
            }
        }
        let mut accounts: Vec<_> = f
            .installments
            .iter()
            .flat_map(|r| [line(tr!("Conto (IBAN)"), r.bank_account.clone()), line("BIC".into(), r.bank.clone())])
            .flatten()
            .collect();
        accounts.dedup();
        payment.extend(accounts);
        let other = [line(tr!("Ordine o riferimento"), f.order.clone())]
            .into_iter()
            .flatten()
            .chain(f.notes.iter().map(|n| {
                json!({
                    "label": tr!("Nota"),
                    "value": n,
                })
            }))
            .collect();
        let sections: Vec<Value> = [
            section(tr!("Chi vende"), party(&f.vendor), false),
            section(tr!("Chi compra"), party(&f.customer), false),
            section(tr!("Voci"), lines, true),
            section(tr!("Imposte"), tax_rates, true),
            section(tr!("Totali"), totals, false),
            section(tr!("Pagamento"), payment, !one),
            section(tr!("Altro"), other, false),
        ]
        .into_iter()
        .flatten()
        .collect();
        json!({
            "title": join(&[kind, f.number.clone()], " "),
            "date": date(&f.date),
            "format": f.file_format,
            "signed": f.is_signed,
            "total": s(if f.total.is_empty() { &f.to_pay } else { &f.total }),
            "sections": sections,
        })
    };
    let invoices: Vec<Value> = l.iter().map(shown).collect();
    json!({
        "invoices": invoices,
        "warning": tr!("Posta mostra che cosa c'è scritto nel file: non controlla la firma né se la fattura è vera."),
    })
}
