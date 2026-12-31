//! The formats that a single country uses, besides the Italian one: Spain, Poland, Austria, Finland, Hungary, Estonia.
use super::*;

pub(super) fn facturae(r: Node) -> Vec<Invoice> {
    let party = |path: &str| {
        first_node(r, &format!("Parties/{path}"))
            .map(|p| {
                let who = first_node(p, "LegalEntity|Individual").unwrap_or(p);
                let company = first_text(who, &["CorporateName"]);
                Party {
                    name: if company.is_empty() {
                        join(
                            &[
                                first_text(who, &["Name"]),
                                first_text(who, &["FirstSurname"]),
                                first_text(who, &["SecondSurname"]),
                            ],
                            " ",
                        )
                    } else {
                        company
                    },
                    vat: first_text(p, &["TaxIdentification/TaxIdentificationNumber"]),
                    code: String::new(),
                    address: first_node(who, "AddressInSpain|OverseasAddress")
                        .map(|a| {
                            join(
                                &[
                                    first_text(a, &["Address"]),
                                    join(&[first_text(a, &["PostCode"]), first_text(a, &["Town"])], " "),
                                    first_text(a, &["PostCodeAndTown"]),
                                    first_text(a, &["Province"]),
                                    first_text(a, &["CountryCode"]),
                                ],
                                ", ",
                            )
                        })
                        .unwrap_or_default(),
                    contacts: join(
                        &[
                            first_text(who, &["ContactDetails/ElectronicMail"]),
                            first_text(who, &["ContactDetails/Telephone"]),
                        ],
                        " · ",
                    ),
                }
            })
            .unwrap_or_default()
    };
    all_nodes(r, "Invoices/Invoice")
        .into_iter()
        .take(MAX_INVOICES)
        .map(|f| Invoice {
            file_format: "Facturae".into(),
            kind: if first_text(f, &["InvoiceHeader/InvoiceClass"]).ends_with('R') {
                Kind::Adjustment
            } else {
                Kind::Invoice
            },
            number: join(
                &[first_text(f, &["InvoiceHeader/InvoiceSeriesCode"]), first_text(f, &["InvoiceHeader/InvoiceNumber"])],
                "/",
            ),
            date: first_text(f, &["InvoiceIssueData/IssueDate"]),
            currency: first_text(f, &["InvoiceIssueData/InvoiceCurrencyCode"]),
            vendor: party("SellerParty"),
            customer: party("BuyerParty"),
            notes: texts(f, "LegalLiterals/LegalReference")
                .into_iter()
                .chain(texts(f, "AdditionalData/InvoiceAdditionalInformation"))
                .collect(),
            lines: all_nodes(f, "Items/InvoiceLine")
                .into_iter()
                .map(|x| Line {
                    text: first_text(x, &["ItemDescription"]),
                    quantity: first_text(x, &["Quantity"]),
                    unit: String::new(),
                    price: first_text(x, &["UnitPriceWithoutTax"]),
                    tax_rate: first_text(x, &["TaxesOutputs/Tax/TaxRate"]),
                    amount: first_text(x, &["GrossAmount", "TotalCost"]),
                })
                .collect(),
            tax_rates: all_nodes(f, "TaxesOutputs/Tax")
                .into_iter()
                .map(|x| TaxRate {
                    percent: first_text(x, &["TaxRate"]),
                    taxable: first_text(x, &["TaxableBase/TotalAmount"]),
                    tax: first_text(x, &["TaxAmount/TotalAmount"]),
                    note: String::new(),
                })
                .collect(),
            net: first_text(f, &["InvoiceTotals/TotalGrossAmountBeforeTaxes"]),
            tax: first_text(f, &["InvoiceTotals/TotalTaxOutputs"]),
            withholding: first_text(f, &["InvoiceTotals/TotalTaxesWithheld"]),
            total: first_text(f, &["InvoiceTotals/InvoiceTotal"]),
            to_pay: first_text(f, &["InvoiceTotals/TotalExecutableAmount", "InvoiceTotals/TotalOutstandingAmount"]),
            installments: all_nodes(f, "PaymentDetails/Installment")
                .into_iter()
                .map(|x| Installment {
                    due_on: first_text(x, &["InstallmentDueDate"]),
                    amount: first_text(x, &["InstallmentAmount"]),
                    bank_account: first_text(x, &["AccountToBeCredited/IBAN", "AccountToBeCredited/AccountNumber"]),
                    bank: first_text(x, &["AccountToBeCredited/BIC"]),
                    mode: match &*first_text(x, &["PaymentMeans"]) {
                        "01" => "contanti",
                        "02" => "addebito",
                        "04" => "bonifico",
                        "11" | "18" => "assegno",
                        "19" => "carta",
                        _ => "",
                    }
                    .into(),
                })
                .collect(),
            ..Default::default()
        })
        .collect()
}

pub(super) fn ksef(r: Node) -> Invoice {
    let party = |path: &str| {
        first_node(r, path)
            .map(|p| Party {
                name: first_text(p, &["DaneIdentyfikacyjne/Nazwa", "DaneIdentyfikacyjne/PelnaNazwa"]),
                vat: first_text(
                    p,
                    &["DaneIdentyfikacyjne/NIP", "DaneIdentyfikacyjne/NrVatUE", "DaneIdentyfikacyjne/NrID"],
                ),
                code: String::new(),
                address: join(
                    &[
                        first_text(p, &["Adres/AdresL1"]),
                        first_text(p, &["Adres/AdresL2"]),
                        first_text(p, &["Adres/KodKraju"]),
                    ],
                    ", ",
                ),
                contacts: join(
                    &[first_text(p, &["DaneKontaktowe/Email"]), first_text(p, &["DaneKontaktowe/Telefon"])],
                    " · ",
                ),
            })
            .unwrap_or_default()
    };
    let f = first_node(r, "Fa").unwrap_or(r);
    // Each rate has its own numbered fields.
    let tax_rates: Vec<_> = [("1", "23"), ("2", "8"), ("3", "5"), ("6_1", "0"), ("7", "")]
        .iter()
        .map(|(n, p)| TaxRate {
            percent: p.to_string(),
            taxable: first_text(f, &[&format!("P_13_{n}")]),
            tax: first_text(f, &[&format!("P_14_{n}")]),
            note: String::new(),
        })
        .filter(|a| !a.taxable.is_empty())
        .collect();
    let bank_account = first_text(f, &["Platnosc/RachunekBankowy/NrRB"]);
    let mode = match &*first_text(f, &["Platnosc/FormaPlatnosci"]) {
        "1" => "contanti",
        "2" => "carta",
        "4" => "assegno",
        "6" => "bonifico",
        _ => "",
    };
    let mut due_on: Vec<String> = texts(f, "Platnosc/TerminPlatnosci/Termin");
    if due_on.is_empty() {
        due_on.push(String::new())
    }
    let from = |start: &str| {
        sum(&f
            .children()
            .filter(|x| x.tag_name().name().starts_with(start) && !x.tag_name().name().ends_with('W'))
            .map(|x| clean_text(x.text().unwrap_or("")))
            .collect::<Vec<_>>())
    };
    Invoice {
        file_format: "KSeF".into(),
        kind: if first_text(f, &["RodzajFaktury"]).starts_with("KOR") { Kind::Adjustment } else { Kind::Invoice },
        number: first_text(f, &["P_2"]),
        date: first_text(f, &["P_1"]),
        currency: first_text(f, &["KodWaluty"]),
        vendor: party("Podmiot1"),
        customer: party("Podmiot2"),
        lines: all_nodes(f, "FaWiersz")
            .into_iter()
            .map(|x| Line {
                text: first_text(x, &["P_7"]),
                quantity: first_text(x, &["P_8B"]),
                unit: first_text(x, &["P_8A"]),
                price: first_text(x, &["P_9A", "P_9B"]),
                tax_rate: first_text(x, &["P_12"]),
                amount: first_text(x, &["P_11", "P_11A"]),
            })
            .collect(),
        net: from("P_13_"),
        tax: from("P_14_"),
        total: first_text(f, &["P_15"]),
        tax_rates,
        installments: due_on
            .into_iter()
            .map(|due_on| Installment {
                due_on,
                mode: mode.into(),
                bank_account: bank_account.clone(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

pub(super) fn ebinterface(r: Node) -> Invoice {
    let party = |path: &str| {
        first_node(r, path)
            .map(|p| Party {
                name: first_text(p, &["Address/Name"]),
                vat: first_text(p, &["VATIdentificationNumber"]),
                code: String::new(),
                address: join(
                    &[
                        first_text(p, &["Address/Street"]),
                        join(&[first_text(p, &["Address/ZIP"]), first_text(p, &["Address/Town"])], " "),
                        first_text(p, &["Address/Country"]),
                    ],
                    ", ",
                ),
                contacts: join(&[first_text(p, &["Address/Email"]), first_text(p, &["Address/Phone"])], " · "),
            })
            .unwrap_or_default()
    };
    let bank = "PaymentMethod/UniversalBankTransaction/BeneficiaryAccount";
    let tax_rates: Vec<_> = all_nodes(r, "Tax/TaxItem")
        .into_iter()
        .chain(all_nodes(r, "Tax/VAT/VATItem"))
        .map(|x| TaxRate {
            percent: first_text(x, &["TaxPercent", "VATRate"]),
            taxable: first_text(x, &["TaxableAmount", "TaxedAmount"]),
            tax: first_text(x, &["TaxAmount", "Amount"]),
            note: first_text(x, &["TaxExemption"]),
        })
        .collect();
    Invoice {
        file_format: "ebInterface".into(),
        kind: match r.attribute("DocumentType") {
            Some("CreditMemo") => Kind::Credit,
            _ => Kind::Invoice,
        },
        number: first_text(r, &["InvoiceNumber"]),
        date: first_text(r, &["InvoiceDate"]),
        currency: r.attribute("InvoiceCurrency").unwrap_or("EUR").into(),
        vendor: party("Biller"),
        customer: party("InvoiceRecipient"),
        order: first_text(r, &["InvoiceRecipient/OrderReference/OrderID"]),
        notes: texts(r, "Comment").into_iter().chain(texts(r, "PaymentMethod/Comment")).collect(),
        lines: all_nodes(r, "Details/ItemList/ListLineItem")
            .into_iter()
            .map(|x| Line {
                text: texts(x, "Description").join(" – "),
                quantity: first_text(x, &["Quantity"]),
                unit: attribute(x, "Quantity", "Unit"),
                price: first_text(x, &["UnitPrice"]),
                tax_rate: first_text(x, &["TaxItem/TaxPercent", "VATRate"]),
                amount: first_text(x, &["LineItemAmount"]),
            })
            .collect(),
        net: sum(&tax_rates.iter().map(|x| x.taxable.clone()).collect::<Vec<_>>()),
        tax: sum(&tax_rates.iter().map(|x| x.tax.clone()).collect::<Vec<_>>()),
        tax_rates,
        total: first_text(r, &["TotalGrossAmount"]),
        to_pay: first_text(r, &["PayableAmount"]),
        installments: vec![Installment {
            due_on: first_text(r, &["PaymentConditions/DueDate"]),
            bank_account: first_text(r, &[&format!("{bank}/IBAN")]),
            bank: first_text(r, &[&format!("{bank}/BIC")]),
            mode: if first_node(r, bank).is_some() {
                "bonifico"
            } else if first_node(r, "PaymentMethod/SEPADirectDebit").is_some() {
                "addebito"
            } else if first_node(r, "PaymentMethod/PaymentCard").is_some() {
                "carta"
            } else {
                ""
            }
            .into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

pub(super) fn finvoice(r: Node) -> Invoice {
    let party = |k: &str| {
        let path = |x: &str| format!("{k}PartyDetails/{k}{x}");
        let slot = |x: &str| first_text(r, &[&format!("{k}PartyDetails/{k}PostalAddressDetails/{x}")]);
        Party {
            name: first_text(r, &[&path("OrganisationName")]),
            vat: first_text(r, &[&path("OrganisationTaxCode")]),
            code: first_text(r, &[&path("PartyIdentifier")]),
            address: join(
                &[
                    slot(&format!("{k}StreetName")),
                    join(&[slot(&format!("{k}PostCodeIdentifier")), slot(&format!("{k}TownName"))], " "),
                    slot("CountryName|CountryCode"),
                ],
                ", ",
            ),
            contacts: join(
                &[
                    first_text(r, &[&format!("{k}CommunicationDetails/{k}EmailaddressIdentifier")]),
                    first_text(r, &[&format!("{k}CommunicationDetails/{k}PhoneNumberIdentifier")]),
                ],
                " · ",
            ),
        }
    };
    let d = first_node(r, "InvoiceDetails").unwrap_or(r);
    Invoice {
        file_format: "Finvoice".into(),
        kind: if first_text(d, &["InvoiceTypeCode"]) == "INV02" { Kind::Credit } else { Kind::Invoice },
        number: first_text(d, &["InvoiceNumber"]),
        date: first_text(d, &["InvoiceDate"]),
        currency: attribute(d, "InvoiceTotalVatIncludedAmount", "AmountCurrencyIdentifier"),
        vendor: party("Seller"),
        customer: party("Buyer"),
        order: first_text(d, &["OrderIdentifier"]),
        notes: texts(d, "InvoiceFreeText"),
        lines: all_nodes(r, "InvoiceRow")
            .into_iter()
            .map(|x| {
                let q = "DeliveredQuantity|InvoicedQuantity";
                Line {
                    text: first_text(x, &["ArticleName", "RowFreeText"]),
                    quantity: first_text(x, &[q]),
                    unit: attribute(x, q, "QuantityUnitCode"),
                    price: first_text(x, &["UnitPriceAmount"]),
                    tax_rate: first_text(x, &["RowVatRatePercent"]),
                    amount: first_text(x, &["RowVatExcludedAmount", "RowAmount"]),
                }
            })
            .filter(|x| *x != Line::default())
            .collect(),
        tax_rates: all_nodes(d, "VatSpecificationDetails")
            .into_iter()
            .map(|x| TaxRate {
                percent: first_text(x, &["VatRatePercent"]),
                taxable: first_text(x, &["VatBaseAmount"]),
                tax: first_text(x, &["VatRateAmount"]),
                note: first_text(x, &["VatFreeText"]),
            })
            .collect(),
        net: first_text(d, &["InvoiceTotalVatExcludedAmount"]),
        tax: first_text(d, &["InvoiceTotalVatAmount"]),
        total: first_text(d, &["InvoiceTotalVatIncludedAmount"]),
        to_pay: first_text(r, &["EpiDetails/EpiPaymentInstructionDetails/EpiInstructedAmount"]),
        installments: vec![Installment {
            due_on: first_text(
                r,
                &[
                    "InvoiceDetails/PaymentTermsDetails/InvoiceDueDate",
                    "EpiDetails/EpiPaymentInstructionDetails/EpiDateOptionDate",
                ],
            ),
            mode: "bonifico".into(),
            bank_account: first_text(
                r,
                &[
                    "EpiDetails/EpiPartyDetails/EpiBeneficiaryPartyDetails/EpiAccountID",
                    "SellerInformationDetails/SellerAccountDetails/SellerAccountID",
                ],
            ),
            bank: first_text(
                r,
                &[
                    "EpiDetails/EpiPartyDetails/EpiBfiPartyDetails/EpiBfiIdentifier",
                    "SellerInformationDetails/SellerAccountDetails/SellerBic",
                ],
            ),
            ..Default::default()
        }],
        ..Default::default()
    }
}

pub(super) fn nav(r: Node, f: Node) -> Invoice {
    let head = first_node(f, "invoiceHead").unwrap_or(f);
    let party = |k: &str| {
        first_node(head, &format!("{k}Info"))
            .map(|p| {
                let tax_code = first_node(p, &format!("{k}TaxNumber"))
                    .or_else(|| first_node(p, "customerVatData/customerTaxNumber"));
                Party {
                    name: first_text(p, &[&format!("{k}Name")]),
                    vat: tax_code
                        .map(|x| {
                            join(
                                &[
                                    first_text(x, &["taxpayerId"]),
                                    first_text(x, &["vatCode"]),
                                    first_text(x, &["countyCode"]),
                                ],
                                "-",
                            )
                        })
                        .unwrap_or_default(),
                    code: String::new(),
                    address: first_node(p, &format!("{k}Address/detailedAddress|simpleAddress"))
                        .map(|a| {
                            join(
                                &[
                                    join(&[first_text(a, &["postalCode"]), first_text(a, &["city"])], " "),
                                    join(
                                        &[
                                            first_text(a, &["streetName"]),
                                            first_text(a, &["publicPlaceCategory"]),
                                            first_text(a, &["number"]),
                                        ],
                                        " ",
                                    ),
                                    first_text(a, &["additionalAddressDetail"]),
                                    first_text(a, &["countryCode"]),
                                ],
                                ", ",
                            )
                        })
                        .unwrap_or_default(),
                    contacts: String::new(),
                }
            })
            .unwrap_or_default()
    };
    let d = first_node(head, "invoiceDetail").unwrap_or(head);
    // Here percentages are fractions: 0.27.
    let hundred = |s: String| decimal(&s).map_or(s, |n| format_units(n * 100));
    let sums = first_node(f, "invoiceSummary").unwrap_or(f);
    Invoice {
        file_format: "NAV".into(),
        kind: if first_node(f, "invoiceReference").is_some() { Kind::Adjustment } else { Kind::Invoice },
        number: first_text(r, &["invoiceNumber"]),
        date: first_text(r, &["invoiceIssueDate"]),
        currency: first_text(d, &["currencyCode"]),
        vendor: party("supplier"),
        customer: party("customer"),
        lines: all_nodes(f, "invoiceLines/line")
            .into_iter()
            .map(|x| Line {
                text: first_text(x, &["lineDescription"]),
                quantity: first_text(x, &["quantity"]),
                unit: first_text(x, &["unitOfMeasureOwn", "unitOfMeasure"]).to_lowercase(),
                price: first_text(x, &["unitPrice"]),
                tax_rate: hundred(first_text(x, &["lineAmountsNormal/lineVatRate/vatPercentage"])),
                amount: first_text(
                    x,
                    &[
                        "lineAmountsNormal/lineNetAmountData/lineNetAmount",
                        "lineAmountsSimplified/lineGrossAmountSimplified",
                    ],
                ),
            })
            .collect(),
        tax_rates: all_nodes(sums, "summaryNormal/summaryByVatRate")
            .into_iter()
            .map(|x| TaxRate {
                percent: hundred(first_text(x, &["vatRate/vatPercentage"])),
                taxable: first_text(x, &["vatRateNetData/vatRateNetAmount"]),
                tax: first_text(x, &["vatRateVatData/vatRateVatAmount"]),
                note: first_text(x, &["vatRate/vatExemption/reason"]),
            })
            .collect(),
        net: first_text(sums, &["summaryNormal/invoiceNetAmount"]),
        tax: first_text(sums, &["summaryNormal/invoiceVatAmount"]),
        total: {
            let v = first_text(sums, &["summaryGrossData/invoiceGrossAmount"]);
            if v.is_empty() {
                sum(&[
                    first_text(sums, &["summaryNormal/invoiceNetAmount"]),
                    first_text(sums, &["summaryNormal/invoiceVatAmount"]),
                ])
            } else {
                v
            }
        },
        installments: vec![Installment {
            due_on: first_text(d, &["paymentDate"]),
            mode: match &*first_text(d, &["paymentMethod"]) {
                "TRANSFER" => "bonifico",
                "CASH" => "contanti",
                "CARD" => "carta",
                _ => "",
            }
            .into(),
            bank_account: first_text(head, &["supplierInfo/supplierBankAccountNumber"]),
            ..Default::default()
        }],
        ..Default::default()
    }
}

pub(super) fn e_arve(f: Node) -> Invoice {
    let party = |path: &str| {
        first_node(f, &format!("InvoiceParties/{path}"))
            .map(|p| {
                let a = first_node(p, "ContactData/LegalAddress|MailAddress");
                Party {
                    name: first_text(p, &["Name"]),
                    vat: first_text(p, &["VATRegNumber"]),
                    code: first_text(p, &["RegNumber"]),
                    address: a
                        .map(|a| {
                            join(
                                &[
                                    first_text(a, &["PostalAddress1"]),
                                    first_text(a, &["PostalAddress2"]),
                                    join(&[first_text(a, &["PostalCode"]), first_text(a, &["City"])], " "),
                                    first_text(a, &["Country"]),
                                ],
                                ", ",
                            )
                        })
                        .unwrap_or_default(),
                    contacts: join(
                        &[first_text(p, &["ContactData/E-mailAddress"]), first_text(p, &["ContactData/PhoneNumber"])],
                        " · ",
                    ),
                }
            })
            .unwrap_or_default()
    };
    let i = first_node(f, "InvoiceInformation").unwrap_or(f);
    let s = first_node(f, "InvoiceSumGroup").unwrap_or(f);
    Invoice {
        file_format: "e-arve".into(),
        kind: if attribute(i, "Type", "type") == "CRE" { Kind::Credit } else { Kind::Invoice },
        number: first_text(i, &["InvoiceNumber"]),
        date: first_text(i, &["InvoiceDate"]),
        currency: first_text(s, &["Currency"]),
        vendor: party("SellerParty"),
        customer: party("BuyerParty"),
        lines: all_nodes(f, "InvoiceItem/InvoiceItemGroup/ItemEntry")
            .into_iter()
            .map(|x| Line {
                text: first_text(x, &["Description"]),
                quantity: first_text(x, &["ItemDetailInfo/ItemAmount"]),
                unit: first_text(x, &["ItemDetailInfo/ItemUnit"]),
                price: first_text(x, &["ItemDetailInfo/ItemPrice"]),
                tax_rate: first_text(x, &["VAT/VATRate"]),
                amount: first_text(x, &["ItemSum", "ItemTotal"]),
            })
            .collect(),
        tax_rates: all_nodes(s, "VAT")
            .into_iter()
            .map(|x| TaxRate {
                percent: first_text(x, &["VATRate"]),
                taxable: first_text(x, &["SumBeforeVAT"]),
                tax: first_text(x, &["VATSum"]),
                note: String::new(),
            })
            .collect(),
        net: sum(&texts(s, "VAT/SumBeforeVAT")),
        tax: first_text(s, &["TotalVATSum"]),
        total: first_text(s, &["TotalToPay", "TotalSum"]),
        to_pay: first_text(f, &["PaymentInfo/PaymentTotalSum"]),
        installments: vec![Installment {
            due_on: first_text(i, &["DueDate"]),
            bank_account: first_text(
                f,
                &[
                    "PaymentInfo/PayToAccount",
                    "InvoiceParties/SellerParty/AccountInfo/IBAN",
                    "InvoiceParties/SellerParty/AccountInfo/AccountNumber",
                ],
            ),
            mode: "bonifico".into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}
