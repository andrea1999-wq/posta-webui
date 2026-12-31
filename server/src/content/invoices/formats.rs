//! The formats of the various countries.
use super::*;

/// All the elements at the end of the path; "A|B" means either name. Prefixes don't count.
pub(super) fn all_nodes<'a, 'i>(n: Node<'a, 'i>, path: &str) -> Vec<Node<'a, 'i>> {
    let mut l = vec![n];
    for step in path.split('/') {
        l = l
            .into_iter()
            .flat_map(|x| x.children())
            .filter(|c| c.is_element() && step.split('|').any(|k| k == c.tag_name().name()))
            .take(MAX_ROWS)
            .collect();
    }
    l
}
pub(super) fn first_node<'a, 'i>(n: Node<'a, 'i>, path: &str) -> Option<Node<'a, 'i>> {
    all_nodes(n, path).into_iter().next()
}
pub(super) fn clean_text(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(1000).collect()
}
/// The first text that isn't empty, trying the paths in order.
pub(super) fn first_text(n: Node, ways: &[&str]) -> String {
    ways.iter()
        .flat_map(|v| all_nodes(n, v))
        .map(|x| clean_text(x.text().unwrap_or("")))
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}
pub(super) fn attribute(n: Node, path: &str, name: &str) -> String {
    first_node(n, path).and_then(|x| x.attribute(name)).map(clean_text).unwrap_or_default()
}
pub(super) fn join(l: &[String], between: &str) -> String {
    l.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(between)
}
pub(super) fn texts(n: Node, path: &str) -> Vec<String> {
    all_nodes(n, path).iter().take(20).map(|x| clean_text(x.text().unwrap_or(""))).filter(|s| !s.is_empty()).collect()
}

pub(super) fn from_xml(b: &[u8]) -> Vec<Invoice> {
    if b.len() > MAX_XML {
        return vec![];
    }
    let s = text(b);
    let Ok(d) = roxmltree::Document::parse(s.trim_start_matches('\u{feff}').trim_start()) else { return vec![] }; // refuses DTDs: no expanding entities
    let r = d.root_element();
    let space = r.tag_name().namespace().unwrap_or("").to_lowercase();
    let mut l = match r.tag_name().name() {
        "FatturaElettronica" | "FatturaElettronicaSemplificata" => pa_invoice(r),
        "Invoice" if space.contains("ebinterface") => vec![ebinterface(r)],
        "Invoice" if space.contains("isdoc") => vec![ubl(r, "ISDOC")],
        "Invoice" | "CreditNote" if space.contains(":ubl:") => vec![ubl(r, "")],
        "CrossIndustryInvoice" | "CrossIndustryDocument" => vec![cii(r)],
        "Facturae" => facturae(r),
        "Faktura" if space.contains("crd.gov.pl") => vec![ksef(r)],
        "Finvoice" => vec![finvoice(r)],
        "InvoiceData" if space.contains("nav.gov.hu") => {
            all_nodes(r, "invoiceMain/invoice").into_iter().map(|f| nav(r, f)).collect()
        }
        "E_Invoice" => all_nodes(r, "Invoice").into_iter().map(e_arve).collect(),
        _ => vec![],
    };
    l.truncate(MAX_INVOICES);
    for f in &mut l {
        f.lines.truncate(MAX_ROWS);
        f.tax_rates.truncate(50);
        f.installments.truncate(100);
        if f.currency.len() != 3 {
            f.currency = "EUR".into()
        }
    }
    l
}

pub(super) fn pa_invoice(r: Node) -> Vec<Invoice> {
    let party = |path: &str| {
        first_node(r, &format!("FatturaElettronicaHeader/{path}"))
            .map(|p| {
                let names = |x: &str| {
                    join(
                        &[first_text(
                            p,
                            &[&format!("DatiAnagrafici/Anagrafica/{x}"), x, &format!("AltriDatiIdentificativi/{x}")],
                        )],
                        "",
                    )
                };
                let company = names("Denominazione");
                let vat = ["DatiAnagrafici/IdFiscaleIVA", "IdFiscaleIVA", "IdentificativiFiscali/IdFiscaleIVA"]
                    .iter()
                    .find_map(|v| first_node(p, v));
                let registered_office = first_node(p, "Sede").or_else(|| first_node(p, "AltriDatiIdentificativi/Sede"));
                Party {
                    name: if company.is_empty() { join(&[names("Nome"), names("Cognome")], " ") } else { company },
                    vat: vat.map(|i| first_text(i, &["IdPaese"]) + &first_text(i, &["IdCodice"])).unwrap_or_default(),
                    code: first_text(
                        p,
                        &["DatiAnagrafici/CodiceFiscale", "CodiceFiscale", "IdentificativiFiscali/CodiceFiscale"],
                    ),
                    address: registered_office
                        .map(|s| {
                            join(
                                &[
                                    join(&[first_text(s, &["Indirizzo"]), first_text(s, &["NumeroCivico"])], " "),
                                    join(
                                        &[
                                            first_text(s, &["CAP"]),
                                            first_text(s, &["Comune"]),
                                            first_text(s, &["Provincia"]),
                                        ],
                                        " ",
                                    ),
                                    first_text(s, &["Nazione"]),
                                ],
                                ", ",
                            )
                        })
                        .unwrap_or_default(),
                    contacts: join(&[first_text(p, &["Contatti/Email"]), first_text(p, &["Contatti/Telefono"])], " · "),
                }
            })
            .unwrap_or_default()
    };
    all_nodes(r, "FatturaElettronicaBody")
        .into_iter()
        .take(MAX_INVOICES)
        .map(|b| {
            let g = first_node(b, "DatiGenerali/DatiGeneraliDocumento").unwrap_or(b);
            let mut f = Invoice {
                file_format: "FatturaPA".into(),
                number: first_text(g, &["Numero"]),
                date: first_text(g, &["Data"]),
                currency: first_text(g, &["Divisa"]),
                vendor: party("CedentePrestatore"),
                customer: party("CessionarioCommittente"),
                kind: match &*first_text(g, &["TipoDocumento"]) {
                    "TD04" | "TD08" => Kind::Credit,
                    "TD05" | "TD09" => Kind::Debit,
                    "TD03" | "TD06" => Kind::Bill,
                    _ => Kind::Invoice,
                },
                order: first_text(b, &["DatiGenerali/DatiOrdineAcquisto/IdDocumento"]),
                notes: texts(g, "Causale"),
                total: first_text(g, &["ImportoTotaleDocumento"]),
                withholding: sum(&texts(g, "DatiRitenuta/ImportoRitenuta")),
                stamp_duty: first_text(g, &["DatiBollo/ImportoBollo"]),
                pension_fund: sum(&texts(g, "DatiCassaPrevidenziale/ImportoContributoCassa")),
                ..Default::default()
            };
            f.lines = all_nodes(b, "DatiBeniServizi/DettaglioLinee")
                .iter()
                .map(|x| Line {
                    text: first_text(*x, &["Descrizione"]),
                    quantity: first_text(*x, &["Quantita"]),
                    unit: first_text(*x, &["UnitaMisura"]),
                    price: first_text(*x, &["PrezzoUnitario"]),
                    tax_rate: first_text(*x, &["AliquotaIVA"]),
                    amount: first_text(*x, &["PrezzoTotale"]),
                })
                .collect();
            f.tax_rates = all_nodes(b, "DatiBeniServizi/DatiRiepilogo")
                .iter()
                .map(|x| TaxRate {
                    percent: first_text(*x, &["AliquotaIVA"]),
                    taxable: first_text(*x, &["ImponibileImporto"]),
                    tax: first_text(*x, &["Imposta"]),
                    note: first_text(*x, &["RiferimentoNormativo", "Natura"]),
                })
                .collect();
            // The simplified one has a single amount per row, tax included.
            let simple: Vec<_> =
                all_nodes(b, "DatiBeniServizi").into_iter().filter(|x| first_node(*x, "Importo").is_some()).collect();
            if !simple.is_empty() {
                f.lines = simple
                    .iter()
                    .map(|x| Line {
                        text: first_text(*x, &["Descrizione"]),
                        tax_rate: first_text(*x, &["DatiIVA/Aliquota"]),
                        amount: first_text(*x, &["Importo"]),
                        ..Default::default()
                    })
                    .collect();
                f.tax = sum(&simple.iter().map(|x| first_text(*x, &["DatiIVA/Imposta"])).collect::<Vec<_>>());
                if f.total.is_empty() {
                    f.total = sum(&f.lines.iter().map(|x| x.amount.clone()).collect::<Vec<_>>())
                }
            } else {
                f.net = sum(&f.tax_rates.iter().map(|x| x.taxable.clone()).collect::<Vec<_>>());
                f.tax = sum(&f.tax_rates.iter().map(|x| x.tax.clone()).collect::<Vec<_>>());
                if f.total.is_empty() {
                    f.total = sum(&[f.net.clone(), f.tax.clone()])
                }
            }
            f.installments = all_nodes(b, "DatiPagamento/DettaglioPagamento")
                .iter()
                .map(|x| Installment {
                    due_on: first_text(*x, &["DataScadenzaPagamento"]),
                    amount: first_text(*x, &["ImportoPagamento"]),
                    bank_account: first_text(*x, &["IBAN"]),
                    bank: first_text(*x, &["BIC"]),
                    mode: match &*first_text(*x, &["ModalitaPagamento"]) {
                        "MP01" | "MP04" => "contanti",
                        "MP02" | "MP03" => "assegno",
                        "MP05" | "MP06" | "MP07" => "bonifico",
                        "MP08" => "carta",
                        "MP12" => "riba",
                        "MP09" | "MP10" | "MP11" | "MP16" | "MP17" | "MP19" | "MP20" | "MP21" => "addebito",
                        "MP18" => "bollettino",
                        "MP23" => "pagopa",
                        _ => "",
                    }
                    .into(),
                })
                .collect();
            f.to_pay = sum(&f.installments.iter().map(|x| x.amount.clone()).collect::<Vec<_>>());
            f
        })
        .collect()
}

/// UNCL 4461, the list used by UBL, CII and ISDOC.
pub(super) fn payment_by_code(c: &str) -> String {
    match c {
        "10" => "contanti",
        "20" | "21" | "22" | "23" => "assegno",
        "30" | "31" | "42" | "57" | "58" => "bonifico",
        "48" | "54" | "55" => "carta",
        "49" | "59" => "addebito",
        _ => "",
    }
    .into()
}

/// UBL, and ISDOC which comes from it.
pub(super) fn ubl(r: Node, file_format: &str) -> Invoice {
    let party = |path: &str| {
        first_node(r, &format!("{path}/Party"))
            .map(|p| Party {
                name: first_text(p, &["PartyLegalEntity/RegistrationName", "PartyName/Name", "Contact/Name"]),
                vat: first_text(p, &["PartyTaxScheme/CompanyID"]),
                code: first_text(p, &["PartyLegalEntity/CompanyID", "PartyIdentification/ID"]),
                address: first_node(p, "PostalAddress")
                    .map(|a| {
                        join(
                            &[
                                join(&[first_text(a, &["StreetName"]), first_text(a, &["BuildingNumber"])], " "),
                                first_text(a, &["AdditionalStreetName"]),
                                join(&[first_text(a, &["PostalZone"]), first_text(a, &["CityName"])], " "),
                                first_text(a, &["Country/Name", "Country/IdentificationCode"]),
                            ],
                            ", ",
                        )
                    })
                    .unwrap_or_default(),
                contacts: join(
                    &[first_text(p, &["Contact/ElectronicMail"]), first_text(p, &["Contact/Telephone"])],
                    " · ",
                ),
            })
            .unwrap_or_default()
    };
    let isdoc = file_format == "ISDOC";
    let profile = first_text(r, &["CustomizationID"]).to_lowercase();
    let code = first_text(r, &["InvoiceTypeCode", "CreditNoteTypeCode", "DocumentType"]);
    let kind = if r.tag_name().name() == "CreditNote" {
        Kind::Credit
    } else {
        match (isdoc, &*code) {
            (true, "2" | "6") | (false, "381" | "396") => Kind::Credit,
            (true, "3") | (false, "383") => Kind::Debit,
            (false, "384") => Kind::Adjustment,
            _ => Kind::Invoice,
        }
    };
    let half = first_node(r, "PaymentMeans");
    let installment = Installment {
        due_on: first_text(
            r,
            &["DueDate", "PaymentMeans/PaymentDueDate", "PaymentMeans/Payment/Details/PaymentDueDate"],
        ),
        amount: String::new(),
        mode: half
            .map(|m| payment_by_code(&first_text(m, &["PaymentMeansCode", "Payment/PaymentMeansCode"])))
            .unwrap_or_default(),
        bank_account: first_text(r, &["PaymentMeans/PayeeFinancialAccount/ID", "PaymentMeans/Payment/Details/IBAN"]),
        bank: first_text(
            r,
            &["PaymentMeans/PayeeFinancialAccount/FinancialInstitutionBranch/ID", "PaymentMeans/Payment/Details/BIC"],
        ),
    };
    Invoice {
        file_format: if isdoc {
            "ISDOC"
        } else if profile.contains("xrechnung") {
            "XRechnung (UBL)"
        } else if profile.contains("peppol") {
            "Peppol (UBL)"
        } else {
            "UBL"
        }
        .into(),
        kind,
        number: first_text(r, &["ID"]),
        date: first_text(r, &["IssueDate"]),
        currency: first_text(r, &["DocumentCurrencyCode", "ForeignCurrencyCode", "LocalCurrencyCode"]),
        vendor: party("AccountingSupplierParty"),
        customer: party("AccountingCustomerParty"),
        order: first_text(r, &["OrderReference/ID", "BuyerReference", "OrderReferences/OrderReference/SalesOrderID"]),
        notes: texts(r, "Note"),
        lines: all_nodes(r, "InvoiceLine|CreditNoteLine")
            .into_iter()
            .chain(all_nodes(r, "InvoiceLines/InvoiceLine"))
            .map(|x| Line {
                text: join(
                    &{
                        let mut l = vec![first_text(x, &["Item/Name"]), first_text(x, &["Item/Description"])];
                        l.dedup();
                        l
                    },
                    " – ",
                ),
                quantity: first_text(x, &["InvoicedQuantity|CreditedQuantity"]),
                unit: attribute(x, "InvoicedQuantity|CreditedQuantity", "unitCode"),
                price: first_text(x, &["Price/PriceAmount", "UnitPrice"]),
                tax_rate: first_text(x, &["Item/ClassifiedTaxCategory/Percent", "ClassifiedTaxCategory/Percent"]),
                amount: first_text(x, &["LineExtensionAmount"]),
            })
            .collect(),
        tax_rates: all_nodes(r, "TaxTotal/TaxSubtotal|TaxSubTotal")
            .into_iter()
            .map(|x| TaxRate {
                percent: first_text(x, &["TaxCategory/Percent"]),
                taxable: first_text(x, &["TaxableAmount"]),
                tax: first_text(x, &["TaxAmount"]),
                note: first_text(x, &["TaxCategory/TaxExemptionReason"]),
            })
            .collect(),
        net: first_text(r, &["LegalMonetaryTotal/TaxExclusiveAmount"]),
        tax: first_text(r, &["TaxTotal/TaxAmount"]),
        total: first_text(r, &["LegalMonetaryTotal/TaxInclusiveAmount"]),
        to_pay: first_text(r, &["LegalMonetaryTotal/PayableAmount"]),
        installments: vec![installment],
        ..Default::default()
    }
}

/// CII, and ZUGFeRD 1 which had the same content under other names.
pub(super) fn cii(r: Node) -> Invoice {
    let profile = first_text(
        r,
        &["ExchangedDocumentContext|SpecifiedExchangedDocumentContext/GuidelineSpecifiedDocumentContextParameter/ID"],
    )
    .to_lowercase();
    let d = first_node(r, "ExchangedDocument|HeaderExchangedDocument").unwrap_or(r);
    let s = first_node(r, "SupplyChainTradeTransaction|SpecifiedSupplyChainTradeTransaction").unwrap_or(r);
    let agreement = first_node(s, "ApplicableHeaderTradeAgreement|ApplicableSupplyChainTradeAgreement").unwrap_or(s);
    let bank_account =
        first_node(s, "ApplicableHeaderTradeSettlement|ApplicableSupplyChainTradeSettlement").unwrap_or(s);
    let sums = first_node(
        bank_account,
        "SpecifiedTradeSettlementHeaderMonetarySummation|SpecifiedTradeSettlementMonetarySummation",
    )
    .unwrap_or(bank_account);
    let party = |path: &str| {
        first_node(agreement, path)
            .map(|p| {
                let tax_code = |schema: &str| {
                    all_nodes(p, "SpecifiedTaxRegistration/ID")
                        .into_iter()
                        .find(|x| x.attribute("schemeID") == Some(schema))
                        .map(|x| clean_text(x.text().unwrap_or("")))
                        .unwrap_or_default()
                };
                Party {
                    name: first_text(p, &["Name"]),
                    vat: tax_code("VA"),
                    code: {
                        let c = tax_code("FC");
                        if c.is_empty() { first_text(p, &["SpecifiedLegalOrganization/ID", "ID"]) } else { c }
                    },
                    address: first_node(p, "PostalTradeAddress")
                        .map(|a| {
                            join(
                                &[
                                    first_text(a, &["LineOne"]),
                                    first_text(a, &["LineTwo"]),
                                    join(&[first_text(a, &["PostcodeCode"]), first_text(a, &["CityName"])], " "),
                                    first_text(a, &["CountryID"]),
                                ],
                                ", ",
                            )
                        })
                        .unwrap_or_default(),
                    contacts: join(
                        &[
                            first_text(p, &["DefinedTradeContact/EmailURIUniversalCommunication/URIID"]),
                            first_text(p, &["DefinedTradeContact/TelephoneUniversalCommunication/CompleteNumber"]),
                        ],
                        " · ",
                    ),
                }
            })
            .unwrap_or_default()
    };
    let (half, currency) = (
        first_node(bank_account, "SpecifiedTradeSettlementPaymentMeans").unwrap_or(bank_account),
        first_text(bank_account, &["InvoiceCurrencyCode"]),
    );
    // The tax can be there twice, also in the seller's own currency.
    let taxes = all_nodes(sums, "TaxTotalAmount");
    let tax = taxes
        .iter()
        .find(|x| x.attribute("currencyID") == Some(&*currency))
        .or(taxes.first())
        .map(|x| clean_text(x.text().unwrap_or("")))
        .unwrap_or_default();
    let (account_iban, account_bic) = (
        first_text(
            half,
            &["PayeePartyCreditorFinancialAccount/IBANID", "PayeePartyCreditorFinancialAccount/ProprietaryID"],
        ),
        first_text(half, &["PayeeSpecifiedCreditorFinancialInstitution/BICID"]),
    );
    let mut installments: Vec<Installment> = all_nodes(bank_account, "SpecifiedTradePaymentTerms")
        .into_iter()
        .map(|x| Installment {
            due_on: first_text(x, &["DueDateDateTime/DateTimeString"]),
            amount: first_text(x, &["PartialPaymentAmount"]),
            ..Default::default()
        })
        .filter(|x| !x.due_on.is_empty())
        .collect();
    if installments.is_empty() {
        installments.push(Installment::default())
    }
    for x in &mut installments {
        x.mode = payment_by_code(&first_text(half, &["TypeCode"]));
        x.bank_account = account_iban.clone();
        x.bank = account_bic.clone();
    }
    Invoice {
        file_format: if profile.contains("xrechnung") {
            "XRechnung (CII)"
        } else if r.tag_name().name() == "CrossIndustryDocument" {
            "ZUGFeRD"
        } else if profile.contains("factur-x") || profile.contains("zugferd") {
            "Factur-X / ZUGFeRD"
        } else {
            "CII"
        }
        .into(),
        kind: match &*first_text(d, &["TypeCode"]) {
            "381" | "396" => Kind::Credit,
            "383" => Kind::Debit,
            "384" => Kind::Adjustment,
            _ => Kind::Invoice,
        },
        number: first_text(d, &["ID"]),
        date: first_text(d, &["IssueDateTime/DateTimeString"]),
        vendor: party("SellerTradeParty"),
        customer: party("BuyerTradeParty"),
        order: first_text(agreement, &["BuyerOrderReferencedDocument/IssuerAssignedID|ID", "BuyerReference"]),
        notes: texts(d, "IncludedNote/Content"),
        lines: all_nodes(s, "IncludedSupplyChainTradeLineItem")
            .into_iter()
            .map(|x| {
                let (a, c) = (
                    "SpecifiedLineTradeAgreement|SpecifiedSupplyChainTradeAgreement",
                    "SpecifiedLineTradeSettlement|SpecifiedSupplyChainTradeSettlement",
                );
                let q = "SpecifiedLineTradeDelivery|SpecifiedSupplyChainTradeDelivery/BilledQuantity";
                Line {
                    text: join(
                        &[first_text(x, &["SpecifiedTradeProduct/Name"]), first_text(x, &["SpecifiedTradeProduct/Description"])],
                        " – ",
                    ),
                    quantity: first_text(x, &[q]),
                    unit: attribute(x, q, "unitCode"),
                    price: first_text(x, &[&format!("{a}/NetPriceProductTradePrice/ChargeAmount")]),
                    tax_rate: first_text(x, &[&format!("{c}/ApplicableTradeTax/RateApplicablePercent|ApplicablePercent")]),
                    amount: first_text(x, &[&format!("{c}/SpecifiedTradeSettlementLineMonetarySummation|SpecifiedTradeSettlementMonetarySummation/LineTotalAmount")]),
                }
            })
            .collect(),
        tax_rates: all_nodes(bank_account, "ApplicableTradeTax")
            .into_iter()
            .map(|x| TaxRate {
                percent: first_text(x, &["RateApplicablePercent|ApplicablePercent"]),
                taxable: first_text(x, &["BasisAmount"]),
                tax: first_text(x, &["CalculatedAmount"]),
                note: first_text(x, &["ExemptionReason"]),
            })
            .collect(),
        net: first_text(sums, &["TaxBasisTotalAmount"]),
        tax,
        total: first_text(sums, &["GrandTotalAmount"]),
        to_pay: first_text(sums, &["DuePayableAmount", "GrandTotalAmount"]),
        installments,
        currency,
        ..Default::default()
    }
}
