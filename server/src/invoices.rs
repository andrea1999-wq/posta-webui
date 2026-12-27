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

// ---- what is around the XML ---------------------------------------------------------------------

/// One element of a signed envelope: tag, start and end of the content, where the next one starts. Italian invoices are
/// often written in pieces without a length (BER), which the usual certificate readers refuse.
fn elemento(b: &[u8], i: usize, livello: u8) -> Option<(u8, usize, usize, usize)> {
    if livello > 16 { return None }
    let (tag, l) = (*b.get(i)?, *b.get(i + 1)?);
    if tag & 0x1f == 0x1f { return None }
    let da = i + 2;
    if l < 0x80 { let a = da + l as usize; return (a <= b.len()).then_some((tag, da, a, a)) }
    if l == 0x80 {
        let mut p = da;
        while b.get(p..p + 2)? != [0, 0] { p = elemento(b, p, livello + 1)?.3; }
        return Some((tag, da, p, p + 2));
    }
    let n = (l & 0x7f) as usize;
    if n > 4 { return None }
    let lungo = b.get(da..da + n)?.iter().fold(0usize, |a, x| a << 8 | *x as usize);
    let (da, a) = (da + n, (da + n).checked_add(lungo)?);
    (a <= b.len()).then_some((tag, da, a, a))
}
fn figli(b: &[u8], da: usize, a: usize) -> Vec<(u8, usize, usize)> {
    let (mut l, mut i) = (vec![], da);
    while i < a && l.len() < 100_000 { let Some((t, x, y, dopo)) = elemento(b, i, 0) else { break }; l.push((t, x, y)); i = dopo; }
    l
}
fn ottetti(b: &[u8], tag: u8, da: usize, a: usize, livello: u8, out: &mut Vec<u8>) {
    if tag & 0x20 == 0 { out.extend_from_slice(&b[da..a]) } else if livello < 8 { for (t, x, y) in figli(b, da, a) { ottetti(b, t, x, y, livello + 1, out) } }
}
/// The content of a .p7m, which is binary or in base64. The signature isn't verified.
fn sbusta(b: &[u8]) -> Option<Vec<u8>> {
    const FIRMATO: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02];
    let testo;
    let b = if b.first() == Some(&0x30) { b } else {
        let s = std::str::from_utf8(b).ok()?;
        let s: String = s.lines().filter(|r| !r.starts_with("-----")).flat_map(str::chars).filter(|c| !c.is_whitespace()).collect();
        testo = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, s).ok()?;
        &testo[..]
    };
    let (_, da, a, _) = elemento(b, 0, 0)?;
    let l = figli(b, da, a);
    let (&(t1, x1, y1), &(t2, x2, y2)) = (l.first()?, l.get(1)?);
    if t1 != 6 || &b[x1..y1] != FIRMATO || t2 != 0xa0 { return None }
    let (_, x, y) = *figli(b, x2, y2).first()?;
    let (_, x, y) = *figli(b, x, y).iter().find(|e| e.0 == 0x30)?;
    let (_, x, y) = *figli(b, x, y).iter().find(|e| e.0 == 0xa0)?;
    let (t, x, y) = *figli(b, x, y).first()?;
    let mut out = vec![];
    ottetti(b, t, x, y, 0, &mut out);
    (!out.is_empty()).then_some(out)
}
/// The files inside a PDF. An attached file is always a stream of its own with its description in clear, so there is no
/// need to read the rest of the document; the formats that carry an invoice don't allow encryption.
fn dal_pdf(b: &[u8]) -> Vec<Vec<u8>> {
    static FLUSSO: LazyLock<Byte> = LazyLock::new(|| Byte::new(r"(?-u)>>\s*stream(?:\r\n|\n|\r)").unwrap());
    static XML: LazyLock<Byte> = LazyLock::new(|| Byte::new(r"(?i-u)/EmbeddedFile\b|/text(?:#2F|/)xml").unwrap());
    static CHIUSO: LazyLock<Byte> = LazyLock::new(|| Byte::new(r"(?-u)endstream").unwrap());
    static OGGETTO: LazyLock<Byte> = LazyLock::new(|| Byte::new(r"(?-u)\bobj\b").unwrap());
    let mut out = vec![];
    for m in FLUSSO.find_iter(b) {
        let prima = &b[m.start().saturating_sub(4096)..m.start()];
        let dizionario = &prima[OGGETTO.find_iter(prima).last().map_or(0, |x| x.end())..];
        if !XML.is_match(dizionario) { continue }
        let resto = &b[m.end()..];
        let mut v = vec![];
        if dizionario.windows(11).any(|w| w == b"FlateDecode") {
            // What was read before an error is good all the same: the end of the stream is often written badly.
            let _ = flate2::read::ZlibDecoder::new(resto).take(MAX_XML as u64).read_to_end(&mut v);
        } else { v.extend_from_slice(&resto[..CHIUSO.find(resto).map_or(resto.len(), |x| x.start())]) }
        out.push(v);
        if out.len() >= 20 { break }
    }
    out
}
fn testo(b: &[u8]) -> Cow<'_, str> {
    let sedici = |f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b[2..].as_chunks::<2>().0.iter().map(|c| f(*c)).collect::<Vec<_>>()).into();
    if b.starts_with(&[0xff, 0xfe]) { return sedici(u16::from_le_bytes) }
    if b.starts_with(&[0xfe, 0xff]) { return sedici(u16::from_be_bytes) }
    // Those that aren't UTF-8 are old Western European files, where each byte is a letter.
    std::str::from_utf8(b).map_or_else(|_| b.iter().map(|c| *c as char).collect::<String>().into(), Cow::Borrowed)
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

// ---- the formats --------------------------------------------------------------------------------

/// All the elements at the end of the path; "A|B" means either name. Prefixes don't count.
fn tutti<'a, 'i>(n: Node<'a, 'i>, via: &str) -> Vec<Node<'a, 'i>> {
    let mut l = vec![n];
    for passo in via.split('/') { l = l.into_iter().flat_map(|x| x.children()).filter(|c| c.is_element() && passo.split('|').any(|k| k == c.tag_name().name())).take(MAX_RIGHE).collect(); }
    l
}
fn uno<'a, 'i>(n: Node<'a, 'i>, via: &str) -> Option<Node<'a, 'i>> { tutti(n, via).into_iter().next() }
fn pulito(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).filter(|c| !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(1000).collect()
}
/// The first text that isn't empty, trying the paths in order.
fn t(n: Node, vie: &[&str]) -> String { vie.iter().flat_map(|v| tutti(n, v)).map(|x| pulito(x.text().unwrap_or(""))).find(|s| !s.is_empty()).unwrap_or_default() }
fn attributo(n: Node, via: &str, nome: &str) -> String { uno(n, via).and_then(|x| x.attribute(nome)).map(pulito).unwrap_or_default() }
fn insieme(l: &[String], tra: &str) -> String { l.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(tra) }
fn testi(n: Node, via: &str) -> Vec<String> { tutti(n, via).iter().take(20).map(|x| pulito(x.text().unwrap_or(""))).filter(|s| !s.is_empty()).collect() }

fn da_xml(b: &[u8]) -> Vec<Fattura> {
    if b.len() > MAX_XML { return vec![] }
    let s = testo(b);
    let Ok(d) = roxmltree::Document::parse(s.trim_start_matches('\u{feff}').trim_start()) else { return vec![] }; // refuses DTDs: no expanding entities
    let r = d.root_element();
    let spazio = r.tag_name().namespace().unwrap_or("").to_lowercase();
    let mut l = match r.tag_name().name() {
        "FatturaElettronica" | "FatturaElettronicaSemplificata" => fattura_pa(r),
        "Invoice" if spazio.contains("ebinterface") => vec![ebinterface(r)],
        "Invoice" if spazio.contains("isdoc") => vec![ubl(r, "ISDOC")],
        "Invoice" | "CreditNote" if spazio.contains(":ubl:") => vec![ubl(r, "")],
        "CrossIndustryInvoice" | "CrossIndustryDocument" => vec![cii(r)],
        "Facturae" => facturae(r),
        "Faktura" if spazio.contains("crd.gov.pl") => vec![ksef(r)],
        "Finvoice" => vec![finvoice(r)],
        "InvoiceData" if spazio.contains("nav.gov.hu") => tutti(r, "invoiceMain/invoice").into_iter().map(|f| nav(r, f)).collect(),
        "E_Invoice" => tutti(r, "Invoice").into_iter().map(e_arve).collect(),
        _ => vec![],
    };
    l.truncate(MAX_FATTURE);
    for f in &mut l { f.righe.truncate(MAX_RIGHE); f.aliquote.truncate(50); f.rate.truncate(100); if f.valuta.len() != 3 { f.valuta = "EUR".into() } }
    l
}

fn fattura_pa(r: Node) -> Vec<Fattura> {
    let parte = |via: &str| uno(r, &format!("FatturaElettronicaHeader/{via}")).map(|p| {
        let nomi = |x: &str| insieme(&[t(p, &[&format!("DatiAnagrafici/Anagrafica/{x}"), x, &format!("AltriDatiIdentificativi/{x}")])], "");
        let ditta = nomi("Denominazione");
        let iva = ["DatiAnagrafici/IdFiscaleIVA", "IdFiscaleIVA", "IdentificativiFiscali/IdFiscaleIVA"].iter().find_map(|v| uno(p, v));
        let sede = uno(p, "Sede").or_else(|| uno(p, "AltriDatiIdentificativi/Sede"));
        Parte {
            nome: if ditta.is_empty() { insieme(&[nomi("Nome"), nomi("Cognome")], " ") } else { ditta },
            iva: iva.map(|i| t(i, &["IdPaese"]) + &t(i, &["IdCodice"])).unwrap_or_default(),
            codice: t(p, &["DatiAnagrafici/CodiceFiscale", "CodiceFiscale", "IdentificativiFiscali/CodiceFiscale"]),
            indirizzo: sede.map(|s| insieme(&[insieme(&[t(s, &["Indirizzo"]), t(s, &["NumeroCivico"])], " "), insieme(&[t(s, &["CAP"]), t(s, &["Comune"]), t(s, &["Provincia"])], " "), t(s, &["Nazione"])], ", ")).unwrap_or_default(),
            contatti: insieme(&[t(p, &["Contatti/Email"]), t(p, &["Contatti/Telefono"])], " · "),
        }
    }).unwrap_or_default();
    tutti(r, "FatturaElettronicaBody").into_iter().take(MAX_FATTURE).map(|b| {
        let g = uno(b, "DatiGenerali/DatiGeneraliDocumento").unwrap_or(b);
        let mut f = Fattura {
            formato: "FatturaPA".into(), numero: t(g, &["Numero"]), data: t(g, &["Data"]), valuta: t(g, &["Divisa"]), venditore: parte("CedentePrestatore"), cliente: parte("CessionarioCommittente"),
            tipo: match &*t(g, &["TipoDocumento"]) { "TD04" | "TD08" => Tipo::Credito, "TD05" | "TD09" => Tipo::Debito, "TD03" | "TD06" => Tipo::Parcella, _ => Tipo::Fattura },
            ordine: t(b, &["DatiGenerali/DatiOrdineAcquisto/IdDocumento"]), note: testi(g, "Causale"), totale: t(g, &["ImportoTotaleDocumento"]),
            ritenuta: somma(&testi(g, "DatiRitenuta/ImportoRitenuta")), bollo: t(g, &["DatiBollo/ImportoBollo"]), cassa: somma(&testi(g, "DatiCassaPrevidenziale/ImportoContributoCassa")),
            ..Default::default()
        };
        f.righe = tutti(b, "DatiBeniServizi/DettaglioLinee").iter().map(|x| Riga { testo: t(*x, &["Descrizione"]), quantita: t(*x, &["Quantita"]), unita: t(*x, &["UnitaMisura"]), prezzo: t(*x, &["PrezzoUnitario"]), aliquota: t(*x, &["AliquotaIVA"]), importo: t(*x, &["PrezzoTotale"]) }).collect();
        f.aliquote = tutti(b, "DatiBeniServizi/DatiRiepilogo").iter().map(|x| Aliquota { percento: t(*x, &["AliquotaIVA"]), imponibile: t(*x, &["ImponibileImporto"]), imposta: t(*x, &["Imposta"]), nota: t(*x, &["RiferimentoNormativo", "Natura"]) }).collect();
        // The simplified one has a single amount per row, tax included.
        let semplici: Vec<_> = tutti(b, "DatiBeniServizi").into_iter().filter(|x| uno(*x, "Importo").is_some()).collect();
        if !semplici.is_empty() {
            f.righe = semplici.iter().map(|x| Riga { testo: t(*x, &["Descrizione"]), aliquota: t(*x, &["DatiIVA/Aliquota"]), importo: t(*x, &["Importo"]), ..Default::default() }).collect();
            f.imposta = somma(&semplici.iter().map(|x| t(*x, &["DatiIVA/Imposta"])).collect::<Vec<_>>());
            if f.totale.is_empty() { f.totale = somma(&f.righe.iter().map(|x| x.importo.clone()).collect::<Vec<_>>()) }
        } else {
            f.netto = somma(&f.aliquote.iter().map(|x| x.imponibile.clone()).collect::<Vec<_>>());
            f.imposta = somma(&f.aliquote.iter().map(|x| x.imposta.clone()).collect::<Vec<_>>());
            if f.totale.is_empty() { f.totale = somma(&[f.netto.clone(), f.imposta.clone()]) }
        }
        f.rate = tutti(b, "DatiPagamento/DettaglioPagamento").iter().map(|x| Rata { scade: t(*x, &["DataScadenzaPagamento"]), importo: t(*x, &["ImportoPagamento"]), conto: t(*x, &["IBAN"]), banca: t(*x, &["BIC"]),
            modo: match &*t(*x, &["ModalitaPagamento"]) { "MP01" | "MP04" => "contanti", "MP02" | "MP03" => "assegno", "MP05" | "MP06" | "MP07" => "bonifico", "MP08" => "carta", "MP12" => "riba", "MP09" | "MP10" | "MP11" | "MP16" | "MP17" | "MP19" | "MP20" | "MP21" => "addebito", "MP18" => "bollettino", "MP23" => "pagopa", _ => "" }.into() }).collect();
        f.da_pagare = somma(&f.rate.iter().map(|x| x.importo.clone()).collect::<Vec<_>>());
        f
    }).collect()
}

/// UNCL 4461, the list used by UBL, CII and ISDOC.
fn modo_un(c: &str) -> String { match c { "10" => "contanti", "20" | "21" | "22" | "23" => "assegno", "30" | "31" | "42" | "57" | "58" => "bonifico", "48" | "54" | "55" => "carta", "49" | "59" => "addebito", _ => "" }.into() }

/// UBL, and ISDOC which comes from it.
fn ubl(r: Node, formato: &str) -> Fattura {
    let parte = |via: &str| uno(r, &format!("{via}/Party")).map(|p| Parte {
        nome: t(p, &["PartyLegalEntity/RegistrationName", "PartyName/Name", "Contact/Name"]),
        iva: t(p, &["PartyTaxScheme/CompanyID"]), codice: t(p, &["PartyLegalEntity/CompanyID", "PartyIdentification/ID"]),
        indirizzo: uno(p, "PostalAddress").map(|a| insieme(&[insieme(&[t(a, &["StreetName"]), t(a, &["BuildingNumber"])], " "), t(a, &["AdditionalStreetName"]), insieme(&[t(a, &["PostalZone"]), t(a, &["CityName"])], " "), t(a, &["Country/Name", "Country/IdentificationCode"])], ", ")).unwrap_or_default(),
        contatti: insieme(&[t(p, &["Contact/ElectronicMail"]), t(p, &["Contact/Telephone"])], " · "),
    }).unwrap_or_default();
    let isdoc = formato == "ISDOC";
    let profilo = t(r, &["CustomizationID"]).to_lowercase();
    let codice = t(r, &["InvoiceTypeCode", "CreditNoteTypeCode", "DocumentType"]);
    let tipo = if r.tag_name().name() == "CreditNote" { Tipo::Credito } else { match (isdoc, &*codice) { (true, "2" | "6") | (false, "381" | "396") => Tipo::Credito, (true, "3") | (false, "383") => Tipo::Debito, (false, "384") => Tipo::Rettifica, _ => Tipo::Fattura } };
    let mezzo = uno(r, "PaymentMeans");
    let rata = Rata {
        scade: t(r, &["DueDate", "PaymentMeans/PaymentDueDate", "PaymentMeans/Payment/Details/PaymentDueDate"]), importo: String::new(),
        modo: mezzo.map(|m| modo_un(&t(m, &["PaymentMeansCode", "Payment/PaymentMeansCode"]))).unwrap_or_default(),
        conto: t(r, &["PaymentMeans/PayeeFinancialAccount/ID", "PaymentMeans/Payment/Details/IBAN"]), banca: t(r, &["PaymentMeans/PayeeFinancialAccount/FinancialInstitutionBranch/ID", "PaymentMeans/Payment/Details/BIC"]),
    };
    Fattura {
        formato: if isdoc { "ISDOC" } else if profilo.contains("xrechnung") { "XRechnung (UBL)" } else if profilo.contains("peppol") { "Peppol (UBL)" } else { "UBL" }.into(),
        tipo, numero: t(r, &["ID"]), data: t(r, &["IssueDate"]), valuta: t(r, &["DocumentCurrencyCode", "ForeignCurrencyCode", "LocalCurrencyCode"]), venditore: parte("AccountingSupplierParty"), cliente: parte("AccountingCustomerParty"),
        ordine: t(r, &["OrderReference/ID", "BuyerReference", "OrderReferences/OrderReference/SalesOrderID"]), note: testi(r, "Note"),
        righe: tutti(r, "InvoiceLine|CreditNoteLine").into_iter().chain(tutti(r, "InvoiceLines/InvoiceLine")).map(|x| Riga {
            testo: insieme(&{ let mut l = vec![t(x, &["Item/Name"]), t(x, &["Item/Description"])]; l.dedup(); l }, " – "), quantita: t(x, &["InvoicedQuantity|CreditedQuantity"]), unita: attributo(x, "InvoicedQuantity|CreditedQuantity", "unitCode"),
            prezzo: t(x, &["Price/PriceAmount", "UnitPrice"]), aliquota: t(x, &["Item/ClassifiedTaxCategory/Percent", "ClassifiedTaxCategory/Percent"]), importo: t(x, &["LineExtensionAmount"]) }).collect(),
        aliquote: tutti(r, "TaxTotal/TaxSubtotal|TaxSubTotal").into_iter().map(|x| Aliquota { percento: t(x, &["TaxCategory/Percent"]), imponibile: t(x, &["TaxableAmount"]), imposta: t(x, &["TaxAmount"]), nota: t(x, &["TaxCategory/TaxExemptionReason"]) }).collect(),
        netto: t(r, &["LegalMonetaryTotal/TaxExclusiveAmount"]), imposta: t(r, &["TaxTotal/TaxAmount"]), totale: t(r, &["LegalMonetaryTotal/TaxInclusiveAmount"]), da_pagare: t(r, &["LegalMonetaryTotal/PayableAmount"]),
        rate: vec![rata], ..Default::default()
    }
}

/// CII, and ZUGFeRD 1 which had the same content under other names.
fn cii(r: Node) -> Fattura {
    let profilo = t(r, &["ExchangedDocumentContext|SpecifiedExchangedDocumentContext/GuidelineSpecifiedDocumentContextParameter/ID"]).to_lowercase();
    let d = uno(r, "ExchangedDocument|HeaderExchangedDocument").unwrap_or(r);
    let s = uno(r, "SupplyChainTradeTransaction|SpecifiedSupplyChainTradeTransaction").unwrap_or(r);
    let accordo = uno(s, "ApplicableHeaderTradeAgreement|ApplicableSupplyChainTradeAgreement").unwrap_or(s);
    let conto = uno(s, "ApplicableHeaderTradeSettlement|ApplicableSupplyChainTradeSettlement").unwrap_or(s);
    let somme = uno(conto, "SpecifiedTradeSettlementHeaderMonetarySummation|SpecifiedTradeSettlementMonetarySummation").unwrap_or(conto);
    let parte = |via: &str| uno(accordo, via).map(|p| {
        let fisco = |schema: &str| tutti(p, "SpecifiedTaxRegistration/ID").into_iter().find(|x| x.attribute("schemeID") == Some(schema)).map(|x| pulito(x.text().unwrap_or(""))).unwrap_or_default();
        Parte {
            nome: t(p, &["Name"]), iva: fisco("VA"), codice: { let c = fisco("FC"); if c.is_empty() { t(p, &["SpecifiedLegalOrganization/ID", "ID"]) } else { c } },
            indirizzo: uno(p, "PostalTradeAddress").map(|a| insieme(&[t(a, &["LineOne"]), t(a, &["LineTwo"]), insieme(&[t(a, &["PostcodeCode"]), t(a, &["CityName"])], " "), t(a, &["CountryID"])], ", ")).unwrap_or_default(),
            contatti: insieme(&[t(p, &["DefinedTradeContact/EmailURIUniversalCommunication/URIID"]), t(p, &["DefinedTradeContact/TelephoneUniversalCommunication/CompleteNumber"])], " · "),
        }
    }).unwrap_or_default();
    let (mezzo, valuta) = (uno(conto, "SpecifiedTradeSettlementPaymentMeans").unwrap_or(conto), t(conto, &["InvoiceCurrencyCode"]));
    // The tax can be there twice, also in the seller's own currency.
    let tasse = tutti(somme, "TaxTotalAmount");
    let tassa = tasse.iter().find(|x| x.attribute("currencyID") == Some(&*valuta)).or(tasse.first()).map(|x| pulito(x.text().unwrap_or(""))).unwrap_or_default();
    let (conto_iban, conto_bic) = (t(mezzo, &["PayeePartyCreditorFinancialAccount/IBANID", "PayeePartyCreditorFinancialAccount/ProprietaryID"]), t(mezzo, &["PayeeSpecifiedCreditorFinancialInstitution/BICID"]));
    let mut rate: Vec<Rata> = tutti(conto, "SpecifiedTradePaymentTerms").into_iter().map(|x| Rata { scade: t(x, &["DueDateDateTime/DateTimeString"]), importo: t(x, &["PartialPaymentAmount"]), ..Default::default() }).filter(|x| !x.scade.is_empty()).collect();
    if rate.is_empty() { rate.push(Rata::default()) }
    for x in &mut rate { x.modo = modo_un(&t(mezzo, &["TypeCode"])); x.conto = conto_iban.clone(); x.banca = conto_bic.clone(); }
    Fattura {
        formato: if profilo.contains("xrechnung") { "XRechnung (CII)" } else if r.tag_name().name() == "CrossIndustryDocument" { "ZUGFeRD" } else if profilo.contains("factur-x") || profilo.contains("zugferd") { "Factur-X / ZUGFeRD" } else { "CII" }.into(),
        tipo: match &*t(d, &["TypeCode"]) { "381" | "396" => Tipo::Credito, "383" => Tipo::Debito, "384" => Tipo::Rettifica, _ => Tipo::Fattura },
        numero: t(d, &["ID"]), data: t(d, &["IssueDateTime/DateTimeString"]), venditore: parte("SellerTradeParty"), cliente: parte("BuyerTradeParty"), ordine: t(accordo, &["BuyerOrderReferencedDocument/IssuerAssignedID|ID", "BuyerReference"]), note: testi(d, "IncludedNote/Content"),
        righe: tutti(s, "IncludedSupplyChainTradeLineItem").into_iter().map(|x| {
            let (a, c) = ("SpecifiedLineTradeAgreement|SpecifiedSupplyChainTradeAgreement", "SpecifiedLineTradeSettlement|SpecifiedSupplyChainTradeSettlement");
            let q = "SpecifiedLineTradeDelivery|SpecifiedSupplyChainTradeDelivery/BilledQuantity";
            Riga {
                testo: insieme(&[t(x, &["SpecifiedTradeProduct/Name"]), t(x, &["SpecifiedTradeProduct/Description"])], " – "), quantita: t(x, &[q]), unita: attributo(x, q, "unitCode"),
                prezzo: t(x, &[&format!("{a}/NetPriceProductTradePrice/ChargeAmount")]), aliquota: t(x, &[&format!("{c}/ApplicableTradeTax/RateApplicablePercent|ApplicablePercent")]),
                importo: t(x, &[&format!("{c}/SpecifiedTradeSettlementLineMonetarySummation|SpecifiedTradeSettlementMonetarySummation/LineTotalAmount")]),
            }
        }).collect(),
        aliquote: tutti(conto, "ApplicableTradeTax").into_iter().map(|x| Aliquota { percento: t(x, &["RateApplicablePercent|ApplicablePercent"]), imponibile: t(x, &["BasisAmount"]), imposta: t(x, &["CalculatedAmount"]), nota: t(x, &["ExemptionReason"]) }).collect(),
        netto: t(somme, &["TaxBasisTotalAmount"]), imposta: tassa, totale: t(somme, &["GrandTotalAmount"]), da_pagare: t(somme, &["DuePayableAmount", "GrandTotalAmount"]), rate, valuta, ..Default::default()
    }
}

fn facturae(r: Node) -> Vec<Fattura> {
    let parte = |via: &str| uno(r, &format!("Parties/{via}")).map(|p| {
        let chi = uno(p, "LegalEntity|Individual").unwrap_or(p);
        let ditta = t(chi, &["CorporateName"]);
        Parte {
            nome: if ditta.is_empty() { insieme(&[t(chi, &["Name"]), t(chi, &["FirstSurname"]), t(chi, &["SecondSurname"])], " ") } else { ditta },
            iva: t(p, &["TaxIdentification/TaxIdentificationNumber"]), codice: String::new(),
            indirizzo: uno(chi, "AddressInSpain|OverseasAddress").map(|a| insieme(&[t(a, &["Address"]), insieme(&[t(a, &["PostCode"]), t(a, &["Town"])], " "), t(a, &["PostCodeAndTown"]), t(a, &["Province"]), t(a, &["CountryCode"])], ", ")).unwrap_or_default(),
            contatti: insieme(&[t(chi, &["ContactDetails/ElectronicMail"]), t(chi, &["ContactDetails/Telephone"])], " · "),
        }
    }).unwrap_or_default();
    tutti(r, "Invoices/Invoice").into_iter().take(MAX_FATTURE).map(|f| Fattura {
        formato: "Facturae".into(), tipo: if t(f, &["InvoiceHeader/InvoiceClass"]).ends_with('R') { Tipo::Rettifica } else { Tipo::Fattura },
        numero: insieme(&[t(f, &["InvoiceHeader/InvoiceSeriesCode"]), t(f, &["InvoiceHeader/InvoiceNumber"])], "/"), data: t(f, &["InvoiceIssueData/IssueDate"]), valuta: t(f, &["InvoiceIssueData/InvoiceCurrencyCode"]),
        venditore: parte("SellerParty"), cliente: parte("BuyerParty"), note: testi(f, "LegalLiterals/LegalReference").into_iter().chain(testi(f, "AdditionalData/InvoiceAdditionalInformation")).collect(),
        righe: tutti(f, "Items/InvoiceLine").into_iter().map(|x| Riga { testo: t(x, &["ItemDescription"]), quantita: t(x, &["Quantity"]), unita: String::new(), prezzo: t(x, &["UnitPriceWithoutTax"]), aliquota: t(x, &["TaxesOutputs/Tax/TaxRate"]), importo: t(x, &["GrossAmount", "TotalCost"]) }).collect(),
        aliquote: tutti(f, "TaxesOutputs/Tax").into_iter().map(|x| Aliquota { percento: t(x, &["TaxRate"]), imponibile: t(x, &["TaxableBase/TotalAmount"]), imposta: t(x, &["TaxAmount/TotalAmount"]), nota: String::new() }).collect(),
        netto: t(f, &["InvoiceTotals/TotalGrossAmountBeforeTaxes"]), imposta: t(f, &["InvoiceTotals/TotalTaxOutputs"]), ritenuta: t(f, &["InvoiceTotals/TotalTaxesWithheld"]), totale: t(f, &["InvoiceTotals/InvoiceTotal"]), da_pagare: t(f, &["InvoiceTotals/TotalExecutableAmount", "InvoiceTotals/TotalOutstandingAmount"]),
        rate: tutti(f, "PaymentDetails/Installment").into_iter().map(|x| Rata { scade: t(x, &["InstallmentDueDate"]), importo: t(x, &["InstallmentAmount"]), conto: t(x, &["AccountToBeCredited/IBAN", "AccountToBeCredited/AccountNumber"]), banca: t(x, &["AccountToBeCredited/BIC"]),
            modo: match &*t(x, &["PaymentMeans"]) { "01" => "contanti", "02" => "addebito", "04" => "bonifico", "11" | "18" => "assegno", "19" => "carta", _ => "" }.into() }).collect(),
        ..Default::default()
    }).collect()
}

fn ksef(r: Node) -> Fattura {
    let parte = |via: &str| uno(r, via).map(|p| Parte { nome: t(p, &["DaneIdentyfikacyjne/Nazwa", "DaneIdentyfikacyjne/PelnaNazwa"]), iva: t(p, &["DaneIdentyfikacyjne/NIP", "DaneIdentyfikacyjne/NrVatUE", "DaneIdentyfikacyjne/NrID"]), codice: String::new(),
        indirizzo: insieme(&[t(p, &["Adres/AdresL1"]), t(p, &["Adres/AdresL2"]), t(p, &["Adres/KodKraju"])], ", "), contatti: insieme(&[t(p, &["DaneKontaktowe/Email"]), t(p, &["DaneKontaktowe/Telefon"])], " · ") }).unwrap_or_default();
    let f = uno(r, "Fa").unwrap_or(r);
    // Each rate has its own numbered fields.
    let aliquote: Vec<_> = [("1", "23"), ("2", "8"), ("3", "5"), ("6_1", "0"), ("7", "")].iter().map(|(n, p)| Aliquota { percento: p.to_string(), imponibile: t(f, &[&format!("P_13_{n}")]), imposta: t(f, &[&format!("P_14_{n}")]), nota: String::new() }).filter(|a| !a.imponibile.is_empty()).collect();
    let conto = t(f, &["Platnosc/RachunekBankowy/NrRB"]);
    let modo = match &*t(f, &["Platnosc/FormaPlatnosci"]) { "1" => "contanti", "2" => "carta", "4" => "assegno", "6" => "bonifico", _ => "" };
    let mut scade: Vec<String> = testi(f, "Platnosc/TerminPlatnosci/Termin");
    if scade.is_empty() { scade.push(String::new()) }
    let da = |inizio: &str| somma(&f.children().filter(|x| x.tag_name().name().starts_with(inizio) && !x.tag_name().name().ends_with('W')).map(|x| pulito(x.text().unwrap_or(""))).collect::<Vec<_>>());
    Fattura {
        formato: "KSeF".into(), tipo: if t(f, &["RodzajFaktury"]).starts_with("KOR") { Tipo::Rettifica } else { Tipo::Fattura }, numero: t(f, &["P_2"]), data: t(f, &["P_1"]), valuta: t(f, &["KodWaluty"]), venditore: parte("Podmiot1"), cliente: parte("Podmiot2"),
        righe: tutti(f, "FaWiersz").into_iter().map(|x| Riga { testo: t(x, &["P_7"]), quantita: t(x, &["P_8B"]), unita: t(x, &["P_8A"]), prezzo: t(x, &["P_9A", "P_9B"]), aliquota: t(x, &["P_12"]), importo: t(x, &["P_11", "P_11A"]) }).collect(),
        netto: da("P_13_"), imposta: da("P_14_"), totale: t(f, &["P_15"]), aliquote, rate: scade.into_iter().map(|scade| Rata { scade, modo: modo.into(), conto: conto.clone(), ..Default::default() }).collect(),
        ..Default::default()
    }
}

fn ebinterface(r: Node) -> Fattura {
    let parte = |via: &str| uno(r, via).map(|p| Parte { nome: t(p, &["Address/Name"]), iva: t(p, &["VATIdentificationNumber"]), codice: String::new(),
        indirizzo: insieme(&[t(p, &["Address/Street"]), insieme(&[t(p, &["Address/ZIP"]), t(p, &["Address/Town"])], " "), t(p, &["Address/Country"])], ", "), contatti: insieme(&[t(p, &["Address/Email"]), t(p, &["Address/Phone"])], " · ") }).unwrap_or_default();
    let banca = "PaymentMethod/UniversalBankTransaction/BeneficiaryAccount";
    let aliquote: Vec<_> = tutti(r, "Tax/TaxItem").into_iter().chain(tutti(r, "Tax/VAT/VATItem")).map(|x| Aliquota { percento: t(x, &["TaxPercent", "VATRate"]), imponibile: t(x, &["TaxableAmount", "TaxedAmount"]), imposta: t(x, &["TaxAmount", "Amount"]), nota: t(x, &["TaxExemption"]) }).collect();
    Fattura {
        formato: "ebInterface".into(), tipo: match r.attribute("DocumentType") { Some("CreditMemo") => Tipo::Credito, _ => Tipo::Fattura }, numero: t(r, &["InvoiceNumber"]), data: t(r, &["InvoiceDate"]), valuta: r.attribute("InvoiceCurrency").unwrap_or("EUR").into(),
        venditore: parte("Biller"), cliente: parte("InvoiceRecipient"), ordine: t(r, &["InvoiceRecipient/OrderReference/OrderID"]), note: testi(r, "Comment").into_iter().chain(testi(r, "PaymentMethod/Comment")).collect(),
        righe: tutti(r, "Details/ItemList/ListLineItem").into_iter().map(|x| Riga { testo: testi(x, "Description").join(" – "), quantita: t(x, &["Quantity"]), unita: attributo(x, "Quantity", "Unit"), prezzo: t(x, &["UnitPrice"]), aliquota: t(x, &["TaxItem/TaxPercent", "VATRate"]), importo: t(x, &["LineItemAmount"]) }).collect(),
        netto: somma(&aliquote.iter().map(|x| x.imponibile.clone()).collect::<Vec<_>>()), imposta: somma(&aliquote.iter().map(|x| x.imposta.clone()).collect::<Vec<_>>()), aliquote,
        totale: t(r, &["TotalGrossAmount"]), da_pagare: t(r, &["PayableAmount"]),
        rate: vec![Rata { scade: t(r, &["PaymentConditions/DueDate"]), conto: t(r, &[&format!("{banca}/IBAN")]), banca: t(r, &[&format!("{banca}/BIC")]), modo: if uno(r, banca).is_some() { "bonifico" } else if uno(r, "PaymentMethod/SEPADirectDebit").is_some() { "addebito" } else if uno(r, "PaymentMethod/PaymentCard").is_some() { "carta" } else { "" }.into(), ..Default::default() }],
        ..Default::default()
    }
}

fn finvoice(r: Node) -> Fattura {
    let parte = |k: &str| {
        let via = |x: &str| format!("{k}PartyDetails/{k}{x}");
        let posto = |x: &str| t(r, &[&format!("{k}PartyDetails/{k}PostalAddressDetails/{x}")]);
        Parte { nome: t(r, &[&via("OrganisationName")]), iva: t(r, &[&via("OrganisationTaxCode")]), codice: t(r, &[&via("PartyIdentifier")]),
            indirizzo: insieme(&[posto(&format!("{k}StreetName")), insieme(&[posto(&format!("{k}PostCodeIdentifier")), posto(&format!("{k}TownName"))], " "), posto("CountryName|CountryCode")], ", "),
            contatti: insieme(&[t(r, &[&format!("{k}CommunicationDetails/{k}EmailaddressIdentifier")]), t(r, &[&format!("{k}CommunicationDetails/{k}PhoneNumberIdentifier")])], " · ") }
    };
    let d = uno(r, "InvoiceDetails").unwrap_or(r);
    Fattura {
        formato: "Finvoice".into(), tipo: if t(d, &["InvoiceTypeCode"]) == "INV02" { Tipo::Credito } else { Tipo::Fattura }, numero: t(d, &["InvoiceNumber"]), data: t(d, &["InvoiceDate"]), valuta: attributo(d, "InvoiceTotalVatIncludedAmount", "AmountCurrencyIdentifier"),
        venditore: parte("Seller"), cliente: parte("Buyer"), ordine: t(d, &["OrderIdentifier"]), note: testi(d, "InvoiceFreeText"),
        righe: tutti(r, "InvoiceRow").into_iter().map(|x| { let q = "DeliveredQuantity|InvoicedQuantity"; Riga { testo: t(x, &["ArticleName", "RowFreeText"]), quantita: t(x, &[q]), unita: attributo(x, q, "QuantityUnitCode"), prezzo: t(x, &["UnitPriceAmount"]), aliquota: t(x, &["RowVatRatePercent"]), importo: t(x, &["RowVatExcludedAmount", "RowAmount"]) } }).filter(|x| *x != Riga::default()).collect(),
        aliquote: tutti(d, "VatSpecificationDetails").into_iter().map(|x| Aliquota { percento: t(x, &["VatRatePercent"]), imponibile: t(x, &["VatBaseAmount"]), imposta: t(x, &["VatRateAmount"]), nota: t(x, &["VatFreeText"]) }).collect(),
        netto: t(d, &["InvoiceTotalVatExcludedAmount"]), imposta: t(d, &["InvoiceTotalVatAmount"]), totale: t(d, &["InvoiceTotalVatIncludedAmount"]), da_pagare: t(r, &["EpiDetails/EpiPaymentInstructionDetails/EpiInstructedAmount"]),
        rate: vec![Rata { scade: t(r, &["InvoiceDetails/PaymentTermsDetails/InvoiceDueDate", "EpiDetails/EpiPaymentInstructionDetails/EpiDateOptionDate"]), modo: "bonifico".into(), conto: t(r, &["EpiDetails/EpiPartyDetails/EpiBeneficiaryPartyDetails/EpiAccountID", "SellerInformationDetails/SellerAccountDetails/SellerAccountID"]), banca: t(r, &["EpiDetails/EpiPartyDetails/EpiBfiPartyDetails/EpiBfiIdentifier", "SellerInformationDetails/SellerAccountDetails/SellerBic"]), ..Default::default() }],
        ..Default::default()
    }
}

fn nav(r: Node, f: Node) -> Fattura {
    let testa = uno(f, "invoiceHead").unwrap_or(f);
    let parte = |k: &str| uno(testa, &format!("{k}Info")).map(|p| {
        let fisco = uno(p, &format!("{k}TaxNumber")).or_else(|| uno(p, "customerVatData/customerTaxNumber"));
        Parte { nome: t(p, &[&format!("{k}Name")]), iva: fisco.map(|x| insieme(&[t(x, &["taxpayerId"]), t(x, &["vatCode"]), t(x, &["countyCode"])], "-")).unwrap_or_default(), codice: String::new(),
            indirizzo: uno(p, &format!("{k}Address/detailedAddress|simpleAddress")).map(|a| insieme(&[insieme(&[t(a, &["postalCode"]), t(a, &["city"])], " "), insieme(&[t(a, &["streetName"]), t(a, &["publicPlaceCategory"]), t(a, &["number"])], " "), t(a, &["additionalAddressDetail"]), t(a, &["countryCode"])], ", ")).unwrap_or_default(), contatti: String::new() }
    }).unwrap_or_default();
    let d = uno(testa, "invoiceDetail").unwrap_or(testa);
    // Here percentages are fractions: 0.27.
    let cento = |s: String| decimale(&s).map_or(s, |n| scritto(n * 100));
    let somme = uno(f, "invoiceSummary").unwrap_or(f);
    Fattura {
        formato: "NAV".into(), tipo: if uno(f, "invoiceReference").is_some() { Tipo::Rettifica } else { Tipo::Fattura }, numero: t(r, &["invoiceNumber"]), data: t(r, &["invoiceIssueDate"]), valuta: t(d, &["currencyCode"]), venditore: parte("supplier"), cliente: parte("customer"),
        righe: tutti(f, "invoiceLines/line").into_iter().map(|x| Riga { testo: t(x, &["lineDescription"]), quantita: t(x, &["quantity"]), unita: t(x, &["unitOfMeasureOwn", "unitOfMeasure"]).to_lowercase(), prezzo: t(x, &["unitPrice"]), aliquota: cento(t(x, &["lineAmountsNormal/lineVatRate/vatPercentage"])), importo: t(x, &["lineAmountsNormal/lineNetAmountData/lineNetAmount", "lineAmountsSimplified/lineGrossAmountSimplified"]) }).collect(),
        aliquote: tutti(somme, "summaryNormal/summaryByVatRate").into_iter().map(|x| Aliquota { percento: cento(t(x, &["vatRate/vatPercentage"])), imponibile: t(x, &["vatRateNetData/vatRateNetAmount"]), imposta: t(x, &["vatRateVatData/vatRateVatAmount"]), nota: t(x, &["vatRate/vatExemption/reason"]) }).collect(),
        netto: t(somme, &["summaryNormal/invoiceNetAmount"]), imposta: t(somme, &["summaryNormal/invoiceVatAmount"]),
        totale: { let v = t(somme, &["summaryGrossData/invoiceGrossAmount"]); if v.is_empty() { somma(&[t(somme, &["summaryNormal/invoiceNetAmount"]), t(somme, &["summaryNormal/invoiceVatAmount"])]) } else { v } },
        rate: vec![Rata { scade: t(d, &["paymentDate"]), modo: match &*t(d, &["paymentMethod"]) { "TRANSFER" => "bonifico", "CASH" => "contanti", "CARD" => "carta", _ => "" }.into(), conto: t(testa, &["supplierInfo/supplierBankAccountNumber"]), ..Default::default() }],
        ..Default::default()
    }
}

fn e_arve(f: Node) -> Fattura {
    let parte = |via: &str| uno(f, &format!("InvoiceParties/{via}")).map(|p| { let a = uno(p, "ContactData/LegalAddress|MailAddress"); Parte { nome: t(p, &["Name"]), iva: t(p, &["VATRegNumber"]), codice: t(p, &["RegNumber"]),
        indirizzo: a.map(|a| insieme(&[t(a, &["PostalAddress1"]), t(a, &["PostalAddress2"]), insieme(&[t(a, &["PostalCode"]), t(a, &["City"])], " "), t(a, &["Country"])], ", ")).unwrap_or_default(), contatti: insieme(&[t(p, &["ContactData/E-mailAddress"]), t(p, &["ContactData/PhoneNumber"])], " · ") } }).unwrap_or_default();
    let i = uno(f, "InvoiceInformation").unwrap_or(f);
    let s = uno(f, "InvoiceSumGroup").unwrap_or(f);
    Fattura {
        formato: "e-arve".into(), tipo: if attributo(i, "Type", "type") == "CRE" { Tipo::Credito } else { Tipo::Fattura }, numero: t(i, &["InvoiceNumber"]), data: t(i, &["InvoiceDate"]), valuta: t(s, &["Currency"]), venditore: parte("SellerParty"), cliente: parte("BuyerParty"),
        righe: tutti(f, "InvoiceItem/InvoiceItemGroup/ItemEntry").into_iter().map(|x| Riga { testo: t(x, &["Description"]), quantita: t(x, &["ItemDetailInfo/ItemAmount"]), unita: t(x, &["ItemDetailInfo/ItemUnit"]), prezzo: t(x, &["ItemDetailInfo/ItemPrice"]), aliquota: t(x, &["VAT/VATRate"]), importo: t(x, &["ItemSum", "ItemTotal"]) }).collect(),
        aliquote: tutti(s, "VAT").into_iter().map(|x| Aliquota { percento: t(x, &["VATRate"]), imponibile: t(x, &["SumBeforeVAT"]), imposta: t(x, &["VATSum"]), nota: String::new() }).collect(),
        netto: somma(&testi(s, "VAT/SumBeforeVAT")), imposta: t(s, &["TotalVATSum"]), totale: t(s, &["TotalToPay", "TotalSum"]), da_pagare: t(f, &["PaymentInfo/PaymentTotalSum"]),
        rate: vec![Rata { scade: t(i, &["DueDate"]), conto: t(f, &["PaymentInfo/PayToAccount", "InvoiceParties/SellerParty/AccountInfo/IBAN", "InvoiceParties/SellerParty/AccountInfo/AccountNumber"]), modo: "bonifico".into(), ..Default::default() }],
        ..Default::default()
    }
}

// ---- numbers and dates ----------------------------------------------------------------------------

const UNITA: i128 = 100_000_000;
/// In hundred-millionths: no rounding surprises in the sums.
fn decimale(s: &str) -> Option<i128> {
    let s = s.trim();
    let (segno, s) = match s.strip_prefix('-') { Some(x) => (-1, x), None => (1, s.strip_prefix('+').unwrap_or(s)) };
    let (i, d) = s.split_once(['.', ',']).unwrap_or((s, ""));
    if i.is_empty() && d.is_empty() || i.len() > 18 || !i.bytes().chain(d.bytes()).all(|c| c.is_ascii_digit()) { return None }
    let d: String = d.chars().chain("00000000".chars()).take(8).collect();
    Some(segno * (if i.is_empty() { 0 } else { i.parse::<i128>().ok()? } * UNITA + d.parse::<i128>().ok()?))
}
fn scritto(n: i128) -> String { format!("{}{}.{:08}", if n < 0 { "-" } else { "" }, n.abs() / UNITA, n.abs() % UNITA) }
/// Empty if there is nothing to add up, or if something isn't a number.
fn somma(l: &[String]) -> String {
    let l: Vec<_> = l.iter().filter(|s| !s.is_empty()).map(|s| decimale(s)).collect();
    if l.is_empty() { return String::new() }
    l.into_iter().sum::<Option<i128>>().map(scritto).unwrap_or_default()
}
/// As the reader's language writes it, with at least `minimo` decimals. What isn't a number stays as it is.
fn numero(s: &str, minimo: usize) -> String {
    let Some(n) = decimale(s) else { return s.to_string() };
    let (migliaia, virgola) = if crate::language::adesso() == crate::language::Lingua::En { (',', '.') } else { ('.', ',') };
    let intero = (n.abs() / UNITA).to_string();
    let mut o = String::from(if n < 0 { "-" } else { "" });
    for (i, c) in intero.chars().enumerate() { if i > 0 && (intero.len() - i).is_multiple_of(3) { o.push(migliaia) } o.push(c); }
    let d = format!("{:08}", n.abs() % UNITA);
    let d = &d[..d.trim_end_matches('0').len().max(minimo)];
    if !d.is_empty() { o.push(virgola); o += d }
    o
}
fn soldi(s: &str, valuta: &str) -> String { if s.is_empty() { return String::new() } format!("{}\u{a0}{}", numero(s, 2), match valuta { "EUR" => "€", "GBP" => "£", "USD" => "$", v => v }) }
fn percento(s: &str) -> String { if decimale(s).is_some() { numero(s, 0) + "%" } else { s.to_string() } }
/// "2026-12-27", "20261227" and what follows them.
fn data(s: &str) -> String {
    let c: String = s.chars().take(10).filter(char::is_ascii_digit).take(8).collect();
    if c.len() != 8 { return s.to_string() }
    let (a, m, g) = (&c[..4], &c[4..6], &c[6..]);
    match crate::language::adesso() { crate::language::Lingua::It => format!("{g}/{m}/{a}"), crate::language::Lingua::De => format!("{g}.{m}.{a}"), crate::language::Lingua::En => {
        let mese = m.parse::<usize>().ok().and_then(|m| ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].get(m.wrapping_sub(1)).copied());
        mese.map_or(s.to_string(), |m| format!("{} {m} {a}", g.trim_start_matches('0')))
    } }
}
/// The codes of the UN/ECE list that people wouldn't recognise.
fn unita(s: &str) -> String { match s { "C62" | "H87" | "EA" | "NAR" | "PCE" | "XPP" | "1" => String::new(), "HUR" => "h".into(), "DAY" => tr!("giorni"), "MON" => tr!("mesi"), "KGM" => "kg".into(), "GRM" => "g".into(), "TNE" => "t".into(), "MTR" => "m".into(), "MTK" => "m²".into(), "MTQ" => "m³".into(), "LTR" => "l".into(), "KWH" => "kWh".into(), "KMT" => "km".into(), x => x.into() } }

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

#[cfg(test)]
mod prove {
    use super::*;
    fn esempio(n: &str) -> Vec<u8> { std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/invoices").join(n)).unwrap() }
    fn der(tag: u8, d: &[u8]) -> Vec<u8> { let mut o = vec![tag, 0x84]; o.extend((d.len() as u32).to_be_bytes()); o.extend(d); o }
    fn ber(tag: u8, d: &[u8]) -> Vec<u8> { let mut o = vec![tag, 0x80]; o.extend(d); o.extend([0, 0]); o }
    /// A signed envelope without the signature, with `e` to wrap each level.
    fn firmato(xml: &[u8], e: fn(u8, &[u8]) -> Vec<u8>, a_pezzi: bool) -> Vec<u8> {
        let dati = if a_pezzi { ber(0x24, &xml.chunks(700).flat_map(|c| der(4, c)).collect::<Vec<_>>()) } else { der(4, xml) };
        let oid = |x: u8| vec![6, 9, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 7, x];
        let contenuto = e(0x30, &[oid(1), e(0xa0, &dati)].concat());
        e(0x30, &[oid(2), e(0xa0, &e(0x30, &[vec![2, 1, 1], der(0x31, &[]), contenuto, der(0x31, &[])].concat()))].concat())
    }
    #[test]
    fn ogni_formato() {
        for (file, formato, tipo, numero, chi, a_chi, righe, totale, scade, conto) in [
            ("fatturapa.xml", "FatturaPA", Tipo::Fattura, "12/A", "Bottega Verdi S.r.l.", "Ida Neri", 2, "134.20", "2027-01-31", "IT60X0542811101000000123456"),
            ("fatturapa-semplificata.xml", "FatturaPA", Tipo::Fattura, "S-7", "Bar Esempio", "Trasporti Rapidi", 1, "12.20", "", ""),
            ("ubl-peppol.xml", "Peppol (UBL)", Tipo::Fattura, "INV-55", "Example Supplies Ltd", "Buyer Example NV", 1, "121.00", "2027-01-15", "BE71096123456769"),
            ("ubl-credit.xml", "XRechnung (UBL)", Tipo::Credito, "GS-3", "Muster GmbH", "Kunde Beispiel", 1, "119.00", "", ""),
            ("cii-facturx.xml", "Factur-X / ZUGFeRD", Tipo::Fattura, "FX-2026-9", "Exemple SARL", "Client Exemple", 1, "120.00", "20270110", "FR7630006000011234567890189"),
            ("facturae.xml", "Facturae", Tipo::Fattura, "A/21", "Ejemplo S.L.", "Ana García López", 1, "121.00", "2027-01-20", "ES9121000418450200051332"),
            ("ksef.xml", "KSeF", Tipo::Fattura, "FV/12/2026", "Przykład Sp. z o.o.", "Klient Testowy", 1, "123.00", "2027-01-10", "61109010140000071219812874"),
            ("ebinterface.xml", "ebInterface", Tipo::Fattura, "RE-81", "Beispiel GmbH", "Kunde GmbH", 1, "120.00", "2027-01-12", "AT611904300234573201"),
            ("finvoice.xml", "Finvoice", Tipo::Fattura, "6684", "Esimerkki Oy", "Asiakas Oy", 1, "1240,00", "20270115", "FI2112345600000785"),
            ("isdoc.xml", "ISDOC", Tipo::Fattura, "FV-2026-1", "Dodavatel s.r.o.", "Odběratel a.s.", 1, "1210.00", "2027-01-29", "CZ6508000000192000145399"),
            ("nav.xml", "NAV", Tipo::Fattura, "2026/00345", "Példa Kft", "Vevő Kft", 1, "1270.00", "2027-01-30", "11773016-11111018-00000000"),
            ("e-arve.xml", "e-arve", Tipo::Fattura, "A-20", "Näidis OÜ", "Klient AS", 1, "122.00", "2027-01-08", "EE382200221020145685"),
        ] {
            let l = leggi(&esempio(file));
            assert_eq!(l.len(), 1, "{file}");
            let f = &l[0];
            let r = f.rate.first().map(|r| (r.scade.as_str(), r.conto.as_str())).unwrap_or_default();
            assert_eq!((&*f.formato, f.tipo, &*f.numero, &*f.venditore.nome, &*f.cliente.nome, f.righe.len(), decimale(&f.totale), r), (formato, tipo, numero, chi, a_chi, righe, decimale(totale), (scade, conto)), "{file}");
            assert!(f.righe.iter().all(|r| !r.testo.is_empty() && decimale(&r.importo).is_some() && decimale(&r.aliquota).is_some()), "{file}: {:?}", f.righe);
            assert!(!f.venditore.iva.is_empty() && !f.venditore.indirizzo.is_empty() && !f.data.is_empty() && !f.firmata, "{file}: {f:?}");
            assert!(file.contains("semplificata") || !f.aliquote.is_empty() && f.aliquote.iter().all(|a| decimale(&a.imposta).is_some() && decimale(&a.imponibile).is_some()) && decimale(&f.netto).is_some(), "{file}: {f:?}");
            assert!(sembra(file, "application/octet-stream", Some(&esempio(file))) && sembra(file, "x", None), "{file}");
        }
    }
    #[test]
    fn firmate_e_dentro_un_pdf() {
        let xml = esempio("fatturapa.xml");
        for b in [firmato(&xml, der, false), firmato(&xml, ber, true), firmato(&firmato(&xml, ber, true), der, false)] {
            let testo = crate::crypto::b64(&b).into_bytes();
            let pem = [b"-----BEGIN PKCS7-----\n".to_vec(), testo.chunks(64).collect::<Vec<_>>().join(&b'\n'), b"\n-----END PKCS7-----\n".to_vec()].concat();
            for x in [&b, &testo, &pem] { let l = leggi(x); assert!(l.len() == 1 && l[0].numero == "12/A" && l[0].firmata) }
            // Cut anywhere, it gives up without crashing.
            for n in (0..b.len()).step_by(97) { leggi(&b[..n]); }
        }
        assert!(sembra("IT01_00001.xml.p7m", "application/pkcs7-mime", None) && !sembra("smime.p7m", "application/pkcs7-mime", None));
        let cii = esempio("cii-facturx.xml");
        let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
        std::io::Write::write_all(&mut z, &cii).unwrap();
        let z = z.finish().unwrap();
        for (filtro, dati) in [("/Filter /FlateDecode", &z), ("", &cii)] {
            let p = [b"%PDF-1.7\n4 0 obj\n<< /Length 9 >>\nstream\nxx endobj\nendstream\nendobj\n5 0 obj\n<< /Type /EmbeddedFile /Subtype /text#2Fxml ".to_vec(), filtro.into(), b" /Params << /Size 12 >> >>\nstream\r\n".to_vec(), dati.clone(), b"\nendstream\nendobj\n%%EOF".to_vec()].concat();
            let l = leggi(&p);
            assert!(l.len() == 1 && l[0].numero == "FX-2026-9", "{filtro}");
            assert!(sembra("conto.pdf", "application/pdf", Some(&p)));
        }
        assert!(!sembra("conto.pdf", "application/pdf", Some(b"%PDF-1.4 niente")) && !sembra("conto.pdf", "application/pdf", None));
    }
    #[test]
    fn quello_che_non_e_una_fattura() {
        for b in ["", "ciao", "<a/>", "<Invoice/>", "<html><body/></html>", "%PDF-1.4", "0\u{80}", "<?xml version=\"1.0\"?><!DOCTYPE a [<!ENTITY b \"c\">]><Finvoice>&b;</Finvoice>"] { assert!(leggi(b.as_bytes()).is_empty(), "{b}") }
        assert!(!sembra("rapporto.xml", "text/xml", Some(b"<feedback/>")) && !sembra("foto.jpg", "image/jpeg", Some(b"FatturaElettronica")));
        // An empty one is shown empty, and hundreds of nested elements don't break anything.
        assert_eq!(vista(&leggi(b"<Finvoice/>"))["invoices"][0]["total"], "");
        assert!(leggi(("<Finvoice>".to_string() + &"<a>".repeat(200) + &"</a>".repeat(200) + "</Finvoice>").as_bytes()).len() == 1);
        // Old files in Latin-1 and those in UTF-16.
        let f = "<Finvoice><SellerPartyDetails><SellerOrganisationName>Pökö</SellerOrganisationName></SellerPartyDetails></Finvoice>";
        let latino: Vec<u8> = f.chars().map(|c| c as u8).collect();
        let sedici: Vec<u8> = [0xff, 0xfe].into_iter().chain(f.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        for b in [latino, sedici] { assert_eq!(leggi(&b)[0].venditore.nome, "Pökö") }
    }
    #[test]
    fn numeri_e_date() {
        assert_eq!((soldi("1234567.5", "EUR"), soldi("-0.123456", "PLN"), numero("2.000", 0), numero("abc", 2), percento("22.00"), percento("zw")), ("1.234.567,50\u{a0}€".into(), "-0,123456\u{a0}PLN".into(), "2".into(), "abc".into(), "22%".into(), "zw".into()));
        assert_eq!((data("2026-12-07"), data("20261207"), data("2026-12-07T10:00:00"), data("domani")), ("07/12/2026".into(), "07/12/2026".into(), "07/12/2026".into(), "domani".into()));
        crate::language::qui(crate::language::Lingua::En, || assert_eq!((soldi("1234.5", "EUR"), data("2026-12-07")), ("1,234.50\u{a0}€".into(), "7 Dec 2026".into())));
        assert_eq!((somma(&["0.10".into(), "0.20".into()]), somma(&["1".into(), "x".into()]), somma(&[])), ("0.30000000".into(), String::new(), String::new()));
    }
    #[test]
    fn come_si_vede() {
        let v = vista(&leggi(&esempio("fatturapa.xml")));
        let f = &v["invoices"][0];
        assert_eq!((&f["title"], &f["date"], &f["total"], &f["signed"]), (&json!("Fattura 12/A"), &json!("27/12/2026"), &json!("134,20\u{a0}€"), &json!(false)));
        let titoli: Vec<_> = f["sections"].as_array().unwrap().iter().map(|s| s["title"].as_str().unwrap()).collect();
        assert_eq!(titoli, ["Chi vende", "Chi compra", "Voci", "Imposte", "Totali", "Pagamento", "Altro"]);
        assert_eq!(f["sections"][2]["rows"][0], json!({ "label": "Tavolo di legno", "note": "2 pz × 50,00\u{a0}€ · IVA 22%", "value": "100,00\u{a0}€" }));
        assert!(f["sections"][5]["rows"].to_string().contains("31/01/2027"));
    }
}
