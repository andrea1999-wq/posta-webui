//! The formats of the various countries.
use super::*;

/// All the elements at the end of the path; "A|B" means either name. Prefixes don't count.
pub(super) fn tutti<'a, 'i>(n: Node<'a, 'i>, via: &str) -> Vec<Node<'a, 'i>> {
    let mut l = vec![n];
    for passo in via.split('/') { l = l.into_iter().flat_map(|x| x.children()).filter(|c| c.is_element() && passo.split('|').any(|k| k == c.tag_name().name())).take(MAX_RIGHE).collect(); }
    l
}
pub(super) fn uno<'a, 'i>(n: Node<'a, 'i>, via: &str) -> Option<Node<'a, 'i>> { tutti(n, via).into_iter().next() }
pub(super) fn pulito(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).filter(|c| !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(1000).collect()
}
/// The first text that isn't empty, trying the paths in order.
pub(super) fn t(n: Node, vie: &[&str]) -> String { vie.iter().flat_map(|v| tutti(n, v)).map(|x| pulito(x.text().unwrap_or(""))).find(|s| !s.is_empty()).unwrap_or_default() }
pub(super) fn attributo(n: Node, via: &str, nome: &str) -> String { uno(n, via).and_then(|x| x.attribute(nome)).map(pulito).unwrap_or_default() }
pub(super) fn insieme(l: &[String], tra: &str) -> String { l.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(tra) }
pub(super) fn testi(n: Node, via: &str) -> Vec<String> { tutti(n, via).iter().take(20).map(|x| pulito(x.text().unwrap_or(""))).filter(|s| !s.is_empty()).collect() }

pub(super) fn da_xml(b: &[u8]) -> Vec<Fattura> {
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

pub(super) fn fattura_pa(r: Node) -> Vec<Fattura> {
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
pub(super) fn modo_un(c: &str) -> String { match c { "10" => "contanti", "20" | "21" | "22" | "23" => "assegno", "30" | "31" | "42" | "57" | "58" => "bonifico", "48" | "54" | "55" => "carta", "49" | "59" => "addebito", _ => "" }.into() }

/// UBL, and ISDOC which comes from it.
pub(super) fn ubl(r: Node, formato: &str) -> Fattura {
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
pub(super) fn cii(r: Node) -> Fattura {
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

pub(super) fn facturae(r: Node) -> Vec<Fattura> {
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

pub(super) fn ksef(r: Node) -> Fattura {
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

pub(super) fn ebinterface(r: Node) -> Fattura {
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

pub(super) fn finvoice(r: Node) -> Fattura {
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

pub(super) fn nav(r: Node, f: Node) -> Fattura {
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

pub(super) fn e_arve(f: Node) -> Fattura {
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
